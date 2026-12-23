# IdeaPot shared-context initiative: final status report

First written 2026-12-22. Refreshed 2026-12-23 as a snapshot of commit `7e03d8f` (`Draft the plan of ticket 13.22`). Source: `tickets.py status` and `tickets.py next` on `main` at that commit. Numbers are counts from those outputs or from the runs cited in section 5; nothing is estimated.

The snapshot is not final. Another session was still working when it was taken: the work tree had five uncommitted files (`README.md`, `e2e/compose-e2e.sh`, `e2e/compose-gate-override.yml`, `scripts/verify-browser.sh`, and a plan file for ticket 17.5), and the ticket states below can move. Re-run `tickets.py status` for the live picture.

## 1. Summary

| Measure | 2026-12-22 | 2026-12-23 (`7e03d8f`) |
|---|---|---|
| Tickets total | 218 | 239 |
| Done | 207 | 218 |
| In progress | 6 | 7 |
| In review | 0 | 4 |
| Planned | 4 | 7 |
| Backlog | 0 | 2 |
| Dropped | 1 | 1 |
| Order conflicts, problems, unpinned dependencies | none (one pre-existing unpinned warning) | none |

Done is 91% of all tickets (218 of 239); it was 95% (207 of 218) before the other session's epics and tickets were added. The drop is from added scope, not from lost work: 11 more tickets are done and 21 tickets were added since 2026-12-22 (239 minus 218).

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
| locale-completion | 2 / 2 | done |
| audit-and-deletion | 41 / 41 | done |
| facilitation-initiative | 9 / 10 | in progress (14.11 backlog) |
| pilot-readiness | 14 / 21 | in progress |
| connector-inputs | 11 / 14 (+1 dropped) | in progress (11.14 in progress, 11.12 planned) |
| turso-dev-cost | 0 / 6 | in progress (17.1 to 17.4 in review, 17.5 in progress, 17.6 planned) |
| pilot-run | 0 / 4 | in progress (16.2 in progress, 16.1, 16.3, 16.4 planned) |

The `status` field inside some epic files is empty; the table above is computed from ticket states. `audit-and-deletion` gained 8.40 and 8.41 (both done) from the other session.

## 3. Remaining tickets

Commit `3556cc1` ("Separate development completion from pilot validation") records a user decision of 2026-12-23: agents run the operator steps once the inputs are supplied, and the user signs each record. In that commit 14.10 became 16.2, 13.21 became 16.3, the two person items of 13.20 became 16.4, and 13.22 aligns the runbooks. The commit says none of the moved confirmations has happened.

| Ticket | Epic | State | Owner or gate | Waits for | Agent preparation |
|---|---|---|---|---|---|
| 14.11 Last question limit taken by another tab stalls automatic questions | facilitation-initiative | backlog | agent | 14.9 (done) | ready to start |
| 13.22 Runbooks accept an agent-run record signed by the user | pilot-readiness | backlog | agent | 13.9, 13.11, 13.19 (done) | ready to start; plan drafted in `7e03d8f` |
| 13.15 Real host name and certificate check | pilot-readiness | in progress | operator | 13.22 | `docs/pilot-host-certificate.md` |
| 13.16 Operating envelope run | pilot-readiness | in progress | operator | 13.11 (done), 13.15 | `scripts/measure-pilot-sample.sh`, `docs/pilot-envelope-run.md` |
| 13.17 Backup restore and secret rotation run | pilot-readiness | planned | operator | 13.16 | form and checker from 13.19 |
| 13.8 Hosted CI run evidence | pilot-readiness | in progress | administrator | the GitHub remote, 13.22 | checklist |
| 13.20 Real-model checklist run | pilot-readiness | in progress | operator and users | 13.9, 13.22 | run procedure in `docs/pilot-evaluation.md`, `scripts/check-pilot-evaluation.sh --filled` |
| 13.10 Refactor sweep (pilot-readiness) | pilot-readiness | planned | agent | 13.8, 13.15, 13.16, 13.17, 13.20, 13.22 | none needed |
| 11.14 Live GitHub and Slack check | connector-inputs | in progress | operator | 13.15, 13.17 | `docs/connector-live-check.md`, `scripts/check-connector-override.sh` |
| 11.12 Refactor sweep (connector-inputs) | connector-inputs | planned | agent | 11.14 | none needed |
| 16.2 SM-C1 second internal session (was 14.10) | pilot-run | in progress | participants, user signs the record | sessions | agent side done |
| 16.3 Set the pilot question limit from the exhaustion record (was 13.21) | pilot-run | planned | operator, user signs | 16.2, 13.11 (done) | none |
| 16.4 Two person items of the real-model checklist | pilot-run | planned | person | 13.20 | none |
| 16.1 Real-case pilot and party review | pilot-run | planned | product owner and team | 13.10, 16.2, 16.3, 16.4, connector-inputs, audit-and-deletion | none |

The "Waits for" column is read from the `after` lists in `tickets.py status`; a bare number in a list means a ticket of the same epic.

In review and in progress, owned by the other session: 17.1 Turso smoke set and scheduled full suite, 17.2 conformance leaves the default test run, 17.3 deadline on process-shared lock waits, 17.4 reflected attention read does not grow with topic count (all four in review), 17.5 sharded full browser suite (in progress), 17.6 Refactor sweep (planned). This session did not review or verify any of them.

## 4. Work completed since the first version of this report

By this session on 2026-12-22 and 2026-12-23:
- **audit-and-deletion** grew from 21 to 39 tickets (8.22 to 8.39). The two seam reviews produced: duplicate AI answer storage, export and draft titles, restore order, in-flight uploads, derived-answer fencing, durable-evidence rules, bound blob-store checks, S3 version listing, PG erase races, read-path leaks, pilot backup rehearsal on real images, and claim and dispute exclusion in private questions and shared summaries.
- **experience-conformance** grew from 35 to 40 tickets (12.37 to 12.41) and is done.
  - 12.37 closed after three consecutive green full Turso runs and one green PG run.
  - The dominant cause of the Turso instability was a full-table scan in `ledger_head` that ran on the serving thread (fixed in `23b7bed`).
  - 12.41 moved Turso port calls to a bounded blocking pool and gave the record client its own runtime. An independent review found one blocker (a cancelled deletion could commit without its result job); it is fixed and tested.
  - 12.40 and 12.38 were closed as superseded by 12.41. Their individual acceptance criteria (five fully traced stalls, matching a real stall to its connection owner) were not met, and the plans say so.
- **Preparation for operator tickets:** 11.14, 13.15, 13.16 and 13.20 forms, scripts and checkers (see section 3). 13.9 and 11.13 were built by another session; 13.9 was split from 13.20.
- **Build disk and Docker (2026-12-23):** see section 7.

By the other session since `0867eed` (35 commits, read from `git log`, not reviewed here): 8.40 and 8.41 (deletion with undetermined uploads, recheck at model dispatch); closure of epics 3, 4, 5, 6, 7, 8, 9, 12 and 15 with recorded waivers and gap tickets; offline revision, topic profile, recipient suggestion and covered-question features; refusals sent as closed codes; the Turso dispatch gate's own lock files and a five-minute bound on process-shared lock waits; an index on Turso events by type; the Turso smoke set with a daily full suite (epic 17); the split of development completion from pilot validation; and tickets 13.22 and 14.11.

## 5. Verification

Run by this session at HEAD `0867eed` on 2026-12-22. Not re-run at `7e03d8f`; the 35 later commits and the uncommitted files belong to another session.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo xtask verify` | pass (`ALL GUARDS PASSED`) |
| `cargo test --workspace --no-fail-fast` on `e55d407` | 293 targets, 5,232 passed, 0 failed |
| Full e2e on `7915c58` | PG 374 / 374, Turso 374 / 374 |
| `tickets.py status` at `0867eed` | no problems, no order conflicts |
| `scripts/pilot-backup.sh --self-test` | pass (also run inside `xtask verify`) |

Run at `7e03d8f`: `tickets.py status` reports no problems, no order conflicts and no unpinned dependencies. Nothing else was run.

## 6. Known residual risks

- **Operator statements are not verifiable by the product.** Real backups, provider copies, keys, the "original store" statement and the host certificate rest on the operator's word. The new decision (agents run the steps, the user signs the record) changes who performs them, not what the product can verify.
- **Uploads that name no material** kept the old gap in deletion tracking when 8.19 closed; 8.40 (done) addresses outcomes that cannot be determined. I did not re-check whether the earlier gap is fully closed.
- **No scheduler** runs the deletion removal pass.
- **Storage-level flip and `reserved_uploads`** cannot tell the registrant from another member and rely on the server path.
- **8.16 per-key listing** is covered by `#[ignore]` live RustFS tests only.
- **Turso stalls of 1 to 3 seconds** remained after 12.41 (about 20 `read_attention_reflected` calls over 1 s per full run); a 5 second object-store timeout can return on a slower host or a larger ledger. Ticket 17.4 (in review) targets the attention read. Details are in `deferred-work.md`, section 12.41.
- **Unexplained one-offs:** `claim-drafts:235` once; a deletion-progress read that can run before `RequestAccepted` is recorded (`material-deletion:326` and `:330`).
- **Still on the serving thread:** the attachment store, connectors, the LLM client, and the account and session stores.
- **Worktree `wt-ideapot-p083`** was kept on 2026-12-22 because it had uncommitted changes. A later check found no `/mnt/build/wt-ideapot*` directory and an empty `cargo-ideapot-wt-p083` target (4 KB). Who removed it, and what happened to its uncommitted changes, is not recorded.
- **`/mnt/build/cargo-ra`**, a retired tripwire that should exist as a file, is missing. The cleanup did not remove it (it is not in the prune log or the helper's action log); when it disappeared is unknown. It was not recreated, per the repository rules.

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
| `/mnt/build/cargo-magicpot` target (`cargo-clean-safe`) | 79,032 files, 166.5 GiB removed; target is now 4 KB (`CACHEDIR.TAG`). Cleaned only after `io full avg10` was at or below 5% for three consecutive 15-second samples; no other deletion or build ran. |
| Docker build cache (this container's dockerd) | 38 entries, 19.88 GB removed; now 0 B. |
| `ideapot-*` Docker images | 672 tags removed. Images went from 700 to 28 and from 28.74 GB to 8.97 GB. The three newest sets are kept (all Turso: `ideapot-verify-dea-ot-turso-57605199`, `-f5e82742`, `-110e9047`; 15 tags). The most recent PG image set was removed too, so the next PG e2e rebuilds its images. |
| `/mnt/build/sccache-magicpot` | contents (8.0 GB) removed, directory kept; two `sccache` servers of the other session use it, and they report zero cache errors afterwards. |
| Four merged git branches | `chore/1.2-stale-doc-fixes`, `epic-3`, `epic-3-critical-path-prep`, `feat/deletion-8-3-dependents` deleted with `git branch -d` after confirming each is an ancestor of `main`. |

After the cleanup `/mnt/build` stood at 85% used with 141 GB free (`df`); the prune is not the only thing moving that number because other projects share the disk. Not done, because they need the owner or cannot be attributed: whole-target retirement of idle targets of other projects, the 17 anonymous Docker volumes (2.3 GB, not attributable to this project), one unreferenced 425 MB image, two unmerged branches (`ci/pg-replay-confirmation`, `ci/turso-e2e-repair`) and three old stashes.
