# IdeaPot shared-context initiative: final status report

Date: 2026-12-22. Source: `tickets.py status` and `tickets.py next` on `main`, plus the verification results recorded below. Nothing in this report is estimated: numbers are counts from those outputs or from the cited runs.

## 1. Summary

| Measure | Value |
|---|---|
| Tickets total | 218 |
| Done | 207 (95%) |
| In progress | 6 (13.8, 13.15, 13.16, 14.10, 13.20, 11.14) |
| Planned | 4 (13.17, 13.10, 11.12, 16.1) |
| Dropped | 1 (11.10) |
| Order conflicts, problems | none |
| Unpinned dependency | `epic-locale-completion` waits on `epic-facilitation-initiative` ticket 14.8, which is not pinned (pre-existing warning) |

Every ticket an agent can build is done. All ten remaining tickets wait for a human: an operator, a participant session, or the administrator's GitHub remote. Two of them (13.10 and 11.12, Refactor sweeps) are agent work that opens only after those human steps finish.

## 2. Epics

| Epic | Done / total | Status |
|---|---|---|
| team-demo | 14 / 14 | done |
| observability | 3 / 3 | done |
| platform-hardening | 1 / 1 | done |
| backend-parity | 12 / 12 | done |
| inputs-and-change | 16 / 16 | done |
| facilitation-depth | 11 / 11 | done |
| officialization-and-impact | 12 / 12 | done |
| client-relay | 11 / 11 | done |
| artifacts-and-handoff | 13 / 13 | done |
| experience-conformance | 40 / 40 | done |
| locale-completion | 1 / 1 | done |
| audit-and-deletion | 39 / 39 | done |
| facilitation-initiative | 9 / 10 | in progress (14.10) |
| pilot-readiness | 14 / 20 | in progress (13.8, 13.15, 13.16, 13.20; 13.17 and 13.10 planned) |
| connector-inputs | 11 / 14 (+1 dropped) | in progress (11.14; 11.12 planned) |
| pilot-run | 0 / 1 | planned (16.1) |

The `status` field inside some epic files is empty; the table above is computed from ticket states.

## 3. Remaining tickets

| Ticket | Epic | State | Owner | Waits for | Agent preparation |
|---|---|---|---|---|---|
| 13.15 Real host name and certificate check | pilot-readiness | in progress | operator | nothing | done: `docs/pilot-host-certificate.md` (rules, host checks, browser checks, record form) |
| 13.16 Operating envelope run | pilot-readiness | in progress | operator | 13.15 | done: `scripts/measure-pilot-sample.sh` (aggregate numbers only), `docs/pilot-envelope-run.md` |
| 13.17 Backup restore and secret rotation run | pilot-readiness | planned | operator | 13.16 | done in 13.19 (form and checker) |
| 11.14 Live GitHub and Slack check | connector-inputs | in progress | operator | 13.15, 13.17 | done: `docs/connector-live-check.md`, `scripts/check-connector-override.sh`, difference table in `docs/connector-credentials.md` |
| 13.8 Hosted CI run evidence | pilot-readiness | in progress | administrator | the GitHub remote | done: checklist |
| 14.10 SM-C1 second internal session | facilitation-initiative | in progress | participants A, B, C | sessions | done: agent side |
| 13.20 Real-model checklist run | pilot-readiness | in progress | operator and users | 13.9 (done), 14.10 | done: run procedure in `docs/pilot-evaluation.md`, `scripts/check-pilot-evaluation.sh --filled` |
| 11.12 Refactor sweep (connector-inputs) | connector-inputs | planned | agent | 11.14 | none needed |
| 13.10 Refactor sweep (pilot-readiness) | pilot-readiness | planned | agent | 13.8, 13.15, 13.16, 13.17, 13.20 | none needed |
| 16.1 Real-case pilot and party review | pilot-run | planned | product owner and team | 13.10, 11.13 (done), audit-and-deletion (done) | none |

Longest remaining chain: `13.15 -> 13.16 -> 13.17 -> 11.14 -> 11.12`, and `13.15 -> 13.16 -> 13.17 -> 13.10 -> 16.1`. 13.8 and 14.10 -> 13.20 are independent of that chain and can run in parallel with it.

## 4. Work completed since the last report

- **audit-and-deletion** grew from 21 to 39 tickets (8.22 to 8.39) and is done. The two seam reviews produced these fixes: duplicate AI answer storage, export and draft titles, restore order, in-flight uploads, derived-answer fencing, durable-evidence rules, bound blob-store checks, S3 version listing, PG erase races, read-path leaks, pilot backup rehearsal on real images, and claim and dispute exclusion in private questions and shared summaries.
- **experience-conformance** grew from 35 to 40 tickets (12.37 to 12.41) and is done.
  - 12.37 closed after three consecutive green full Turso runs and one green PG run.
  - The dominant cause of the Turso instability was a full-table scan in `ledger_head` that ran on the serving thread (fixed in `23b7bed`).
  - 12.41 moved Turso port calls to a bounded blocking pool and gave the record client its own runtime (`5a55b02`, `e3b0312`, `7915c58`). An independent review found one blocker (a cancelled deletion could commit without its result job); it is fixed and tested.
  - 12.40 and 12.38 were closed as superseded by 12.41. Their individual acceptance criteria (five fully traced stalls, matching a real stall to its connection owner) were not met, and the plans say so.
- **connector-inputs, pilot-readiness**: preparation for 11.14, 13.15, 13.16, 13.20; 13.9 and 11.13 built by another session; 13.9 split from 13.20.

## 5. Verification at HEAD `0867eed`

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo xtask verify` | pass (`ALL GUARDS PASSED`) |
| `cargo test --workspace --no-fail-fast` on `e55d407` | 293 targets, 5,232 passed, 0 failed |
| Full e2e on `7915c58` | PG 374 / 374, Turso 374 / 374 |
| `tickets.py status` | no problems, no order conflicts |
| `scripts/pilot-backup.sh --self-test` | pass (also run inside `xtask verify`) |

## 6. Known residual risks

- **Operator statements are not verifiable by the product.** Real backups, provider copies, keys, the "original store" statement and the host certificate rest on the operator's word.
- **Uploads that name no material** keep the old gap in deletion tracking.
- **No scheduler** runs the deletion removal pass.
- **Storage-level flip and `reserved_uploads`** cannot tell the registrant from another member and rely on the server path.
- **8.16 per-key listing** is covered by `#[ignore]` live RustFS tests only.
- **Turso stalls of 1 to 3 seconds** remain (about 20 `read_attention_reflected` calls over 1 s per full run); a 5 second object-store timeout can return on a slower host or a larger ledger. Details are in `deferred-work.md`, section 12.41.
- **Unexplained one-offs:** `claim-drafts:235` once; a deletion-progress read that can run before `RequestAccepted` is recorded (`material-deletion:326` and `:330`).
- **Still on the serving thread:** the attachment store, connectors, the LLM client, and the account and session stores.
- **Worktree `wt-ideapot-p083`** was kept earlier because it had uncommitted changes. A later check found no `/mnt/build/wt-ideapot*` directory and an empty `cargo-ideapot-wt-p083` target (4 KB), so it is no longer present; who removed it, and what happened to its uncommitted changes, is not recorded.
- **Disk:** see section 7.

## 7. Build disk

On 2026-12-22 `build-pressure clean --apply --until-below 60` pruned the `auto` candidates only: stale test executables and `debug/incremental` directories under `/mnt/build/cargo-*`. Each target was lock-checked and process-audited by the script at apply time. No target was removed; the retired `/mnt/build/cargo` tripwire (a read-only regular file), `sccache`, Docker images, volumes and the Docker build cache were not touched. `/mnt/build/cargo-ra`, the other retired tripwire, does not exist now. The prune log and the helper's action log (`~/.local/state/build-pressure/2026-12-22.jsonl`) never mention it, so this cleanup did not remove it; when it disappeared is unknown, and per the repository rules it was not recreated. The owner should decide whether it must be restored.

| Target | Unlinked |
|---|---|
| cargo-rustain-e26 | ~109 GB |
| cargo-rustain-feat | ~104 GB |
| cargo-maos | ~72 GB |
| cargo-kr-law-mcp-server | ~55 GB |
| cargo-rustain-int | ~53 GB |

`/mnt/build` went from 90.3% to 56.0% used (free 88 GB to 400 GB, measured by `df`). The run stopped at the 60% target, so `cargo-rustain-s267` (~20 GB) and `cargo-magicpot` (~8 GB) were left. Other projects' targets were pruned only in the regenerable classes above; their next build recompiles what was removed. Not done, because they need the owner: the shared Docker build cache (about 109 GB reclaimable on the host), whole-target retirement of idle targets, and the empty `cargo-ideapot-wt-*` directories (25 of them, 100 KB in total).
