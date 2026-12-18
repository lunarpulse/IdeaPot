---
title: '8.18 복구 뒤 재요청하면 이미 접수된 삭제 진행 상태를 돌려준다'
type: 'bugfix'
ticket: '18'
created: '2026-12-18'
status: 'done'
baseline_revision: '3228534af47c1ee0bf8cd02cb0b13b57071fe1ce'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter','edge-case-hunter','verification-gap','intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/epic-audit-and-deletion.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-7-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-14-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** A restore replays a deletion request the backup lacks as a new event whose header actor is the system and whose causation is the cause event id. When the person then asks again, `first_receipt` (`material_deletion.rs`) looks for the receipt under the header actor and a command id that are not the person's (the actor does not even parse as a uuid), finds none and answers a retryable `Unavailable`, forever: 8.7 risk (b), 8.11 leftover (c).

**Approach:** Read the result from the request that already exists. For a request a replay wrote, the receipt is the replay's own idempotency record (key `recovery-replay:<cause>`, which the replay commit stored with the event's cursor tokens). The service rebuilds the result (`target_id` = the material, `cursor` = the replay event's cursor token) from it, binds the person's key to it with the existing empty `bind_key` batch, and answers like a normal retry: no new event, no new effect.

## Boundaries & Constraints

**Always:** The judgments before the receipt stay as they are (human, current topic member, visible material, registrant or persisted administrator, recording port): authority does not widen (8.1) and a refused person learns nothing. Only a request whose header actor is the replay actor (`REPLAY_ACTOR_ID`, system) uses the replay receipt; every other receipt that cannot be read stays `Unavailable` (an error is never turned into success). The progress row the requester sees (`read_progress`) is derived from the one request, so it shows the same stage before and after the repeat.

**Never:** Write a person's receipt on replay, change the recovery record format or the replay's header actor, add a ledger event, field, wire shape, tag or golden, widen who may ask, reopen 8.7/8.14 behavior, change the UI.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Repeat after restore | Backup lacks request R; accepted effect in record; replay wrote R (actor system); registrant sends the request again with a new command id | `Ok` with `target_id` = material, `cursor` = the replay event's cursor; ledger event count unchanged; no new record effect; progress same stage as before | No error |
| Same key twice | The repeat above is sent again with the same command id | Same result from the bound key | No error |
| Other person | Member without the right (or non-member) asks the same material | Same `NotFound` as before the restore; nothing written | `NotFound` |
| Receipt unreadable | Replayed request whose replay receipt is absent | `Unavailable` (retryable), nothing written | `Unavailable` |
| Ordinary repeat | Request written by the person | Unchanged: first receipt, no new event | unchanged |

</intent-contract>

## Code Map

- `crates/application/src/services/material_deletion.rs` -- `first_receipt` (fails with `Unavailable` when `first.actor` is not a uuid) and its caller; branch on `first.replayed`.
- `crates/application/src/services/workbench.rs` -- `DeletionRefs` and the fold of `MaterialDeletionRequested` (`recorded.header.actor`, `causation_id`): add `replayed: bool` = header actor is `ActorKind::System` with id `REPLAY_ACTOR_ID`.
- `crates/application/src/recovery_replay.rs` -- `idempotency_key`/`request_digest` (private, keyed by `effect.cause_event_id` and `EffectKind` tag) and `REPLAY_COMMAND_TYPE`: expose one `pub(crate)` function that looks up the replay receipt of a cause for `EffectKind::MaterialDeletionRequested`, reusing the same key and digest code (no second copy of the constants).
- `crates/application/src/testkit/recovery_replay_scenario.rs` -- shared scenarios (`Script`, `dump`, `Replayer`, `RecordingCommitPort`, `try_owner_workbench_command`); add `recovery_rerequest_scenario` run by memory (`crates/application/tests/recovery_replay.rs`), Turso (`crates/adapters/tests/turso_recovery_replay.rs`) and PG (`crates/adapters/tests/pg_recovery_replay.rs`, ignored, compose PG).
- `crates/application/tests/deletion_progress.rs` -- how `read_progress` is driven (stage comparison helper to reuse).
- `docs/pilot-operations.md` ("A deletion request is replayed and then carried out again", ~l.520) -- one sentence: a repeat request after a restore answers with the existing request, not an error.
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- sections 8.7 risk (b) and 8.11 leftover (c): mark resolved (8.18).

## Tasks & Acceptance

**Execution:**
- [ ] `recovery_replay.rs`, `workbench.rs`, `material_deletion.rs` -- implement the replay-receipt path above -- the result is read from the existing request.
- [ ] `recovery_replay_scenario.rs` + three backend test files -- scenario `recovery_rerequest_scenario`: live history makes an accepted request through a `RecordingCommitPort`; the old dump (`dump`) restored with `restore_apply`; the registrant re-requests through `handle_workbench` over a recording port on the restored store with a NEW command id; assert Ok, event count and record segments unchanged, result cursor equals the replay event's cursor, the same key again gives the same result, `read_progress` stage identical before and after, an unauthorized member gets `NotFound` with nothing written -- all on three backends; it must fail with the fix reverted (`Unavailable`).
- [ ] `docs/pilot-operations.md`, `deferred-work.md` -- doc and resolved marks.

**Acceptance Criteria:**
- Given a restored database whose request was replayed, when the registrant or a persisted administrator asks again, then the answer is the existing request's result with no new commit or effect, on memory, Turso and PostgreSQL.
- Given the same state, when a person without the right asks, then the answer and the writes are what they were before the restore.

## Implementation Notes

Full route: an edit-only subagent implemented the plan, the orchestrator compiled and ran everything. Files: `recovery_replay.rs` (key/digest take the cause id; `deletion_replay_receipt`; `is_replay_actor`), `workbench.rs` (`DeletionRefs.replayed`), `material_deletion.rs` (`replayed_result`), `recovery_replay_scenario.rs` (`recovery_rerequest_scenario`, helpers), memory/Turso/PG test wiring, `docs/pilot-operations.md`, `deferred-work.md` (8.7 (b), 8.11 (c) resolved, new 8.18 section). Surprise: none; the replay's own idempotency record already carries the cursor tokens on all three stores. The replay batch holds one event, so the last cursor token is that event's. Mutation: `if false && first.replayed` made the scenario fail at the re-request (`Unavailable`); reverted.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 27 findings — high 0, medium 7, low 12, false 8, maybe-false 0 (several rows are the same defect reported by more than one lens; they share a fix)
- findings:
  - `[medium]` `patch` blind-1: failure paths of `replayed_result` untested — patched: scenario wraps the commit port (`ReplayLookupFault`) so an absent replay record and an empty cursor token each give `Unavailable` with nothing written and the key unbound.
  - `[medium]` `patch` blind-2: administrator path untested — patched: MEMBER_B is designated a sharing administrator on the restored store and gets the registrant's result and progress; MEMBER_D stays `NotFound`.
  - `[low]` `patch` blind-3: key reuse for another material after a replay unpinned — patched: same command id for `SHARED_MATERIAL` asserts `Conflict`, nothing written.
  - `[low]` `patch` blind-4: `replayed` boolean overloads `command_id` and the Fold duplicates the replay-actor test — patched with `is_replay_actor` in `recovery_replay.rs`; the two-variant enum refactor was not done (larger change, no caller diverges: one reader of `replayed`).
  - `[low]` `patch` blind-5: no 8.18 section in `deferred-work.md` — added with resolution, remaining items and verification state.
  - `[low]` `patch` blind-6: docs thin — added the `NotFound` for others and the retryable error when the replay record cannot be read.
  - `[low]` `reject` blind-7a: `effects.len() == 2` fragile — stage A's effects are fixed by the scenario itself; a change there should fail loudly.
  - `[false]` `reject` blind-7b: `kind` parameter of `request_digest` is dead flexibility — `already_replayed` and the replay commit pass the effect's own kind.
  - `[low]` `reject` blind-7c: single-use helpers — test helpers, no harm.
  - `[false]` `reject` blind-7d: PG not shown run — run with `--include-ignored` (see Auto Run Result).
  - `[medium]` `patch` edge-1: Unavailable arms unexercised — same fix as blind-1.
  - `[medium]` `patch` edge-2: admin branch unverified — same fix as blind-2.
  - `[low]` `patch` edge-3: key conflict on the replayed path — same fix as blind-3.
  - `[low]` `reject` edge-4: a non-replay system actor request keeps `Unavailable` — no producer of such a request exists; recorded as residual (d) in `deferred-work.md`.
  - `[false]` `reject` edge-5: several cursor tokens in the replay batch — `plan` builds one `MaterialDeletionRequested` event with `writes_reason: false`; the last token is that event's, and the scenario asserts it equals the replay receipt's last sequence number.
  - `[false]` `reject` edge-6: `bind_key`'s empty batch recorded as a segment — the scenario asserts the record's segments are unchanged after both calls, passing on memory, Turso and PG.
  - `[medium]` `patch` gap-1: administrator re-request not exercised — same fix as blind-2.
  - `[medium]` `patch` gap-2: Unavailable fallbacks untested (filed `defer`) — patched with blind-1, they are in the ticket's own scope ("not all errors become success").
  - `[false]` `reject` gap-3: PG scenario ignored by default — matches the neighbouring pg scenarios and was run with `--include-ignored`.
  - `[false]` `reject` gap-other: `deferred-work.md` line truncated — display truncation only; the file holds the full text.
  - `[low]` `reject` intent-1: progress row is not a changed surface — the ticket's contract is the existing request's result; the row is derived from that one request (8.9) and needs no code; the scenario reads it.
  - `[low]` `reject` intent-2: progress equality weak — before/after on one request is what exists; the administrator's row is also compared with the registrant's.
  - `[medium]` `patch` intent-3: unauthorized visibility tested on the command only — patched: `read_progress` as MEMBER_B (before designation) and MEMBER_D asserts `NotFound`.
  - `[low]` `reject` intent-4: idempotency rows not counted — the key bind is the existing `bind_key` behaviour; "no new commit" is ledger events and record segments.
  - `[false]` `reject` intent-5: delivery surfaces not exercised — no web, wire or CLI code changed.
  - `[low]` `reject` intent-6: detection by actor — same as edge-4.
  - `[false]` `reject` intent-7: PG not in default run — ran with `--include-ignored`.

### 2026-12-18 — Patch re-verification
- the patched scenario passed on memory, Turso and PG after the fixes (see Auto Run Result).

## Auto Run Result

**Summary.** A repeat request after a restore now answers from the existing request: for a request a recovery replay wrote (header actor `recovery-replay`), `replayed_result` reads the replay's own idempotency record (`recovery-replay:<cause>`, committed with the event) and returns `target_id` = the material and `cursor` = the replay event's token, binds the person's key with the existing empty `bind_key` batch, and writes no event, effect or record segment. Authority is unchanged (the judgments before the receipt are untouched); an absent replay record or empty cursor stays the retryable `Unavailable`.

**Files changed.**
- `crates/application/src/recovery_replay.rs` -- key and digest take the cause id; `deletion_replay_receipt`; `is_replay_actor`.
- `crates/application/src/services/workbench.rs` -- `DeletionRefs.replayed`.
- `crates/application/src/services/material_deletion.rs` -- `replayed_result` and its branch.
- `crates/application/src/testkit/recovery_replay_scenario.rs` -- `recovery_rerequest_scenario` (+ helpers `progress_as`, `ReplayLookupFault`, admin designation).
- `crates/application/tests/recovery_replay.rs`, `crates/adapters/tests/turso_recovery_replay.rs`, `crates/adapters/tests/pg_recovery_replay.rs` -- run the scenario on memory, Turso, PostgreSQL.
- `docs/pilot-operations.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- operator note; 8.7 (b) and 8.11 (c) marked resolved, new 8.18 section.
- this plan.

**Review.** 27 findings from four lenses (blind-hunter, edge-case-hunter, verification-gap, intent-alignment): patches applied for administrator path, `Unavailable` arms, cross-material key reuse, unauthorized `read_progress`, replay-actor helper, 8.18 deferred-work section and docs; deferred 0; rejected: `effects.len()` fragility, single-use helpers, dead `kind` parameter (false), several cursor tokens (false), segment recorded by `bind_key` (false), non-replay system actor (no producer; residual), progress-row-not-a-changed-surface and weak equality (reasons in the log), delivery surfaces (nothing changed), PG ignored by default (run). Patched entries: medium 7 rows (4 distinct fixes), low 5 rows. Follow-up review recommended: false (no `high` patched; fewer than two distinct medium fixes beyond test additions).

**Verification (A8, logs under `/tmp/b818`, `RUST_LOG=warn`, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`).**
- `cargo fmt --all` exit 0.
- Mutation `if false && first.replayed`: `cargo test -p ideapot-application --test recovery_replay rerequest` exit 101 (scenario fails at the re-request); reverted.
- `cargo clippy -p ideapot-application -p ideapot-adapters --all-targets --all-features -- -D warnings` exit 0 (before the patch pass; the patch pass is covered by `cargo xtask verify`'s clippy stage). A whole-workspace `--all-features` clippy (`--workspace --all-targets --all-features`, exit 101) fails to compile `ideapot-web`'s lib test on `crate::form::tests` imports; no web file is touched by this change and the project's own clippy stage inside `cargo xtask verify` passes (exit 0).
- `cargo test -p ideapot-application --test recovery_replay` exit 0 (27 passed) after the patches; `cargo test -p ideapot-application` exit 0.
- `cargo test -p ideapot-adapters --features turso --test turso_recovery_replay --test turso_persistence_conformance` exit 0 (4 and 15 passed).
- `cargo test -p ideapot-adapters --features pg --test pg_recovery_replay -- --include-ignored` exit 0 (4 passed, testcontainers PostgreSQL).
- `cargo xtask conformance` exit 0 (3 backends, transcripts identical).
- `cargo xtask verify` exit 0 (ALL GUARDS PASSED).
- No e2e run: no web, wire or screen code changed (the answer shape and progress row are unchanged), so `check:helpers`/typecheck have no changed specs.

**Residual risks.** A non-replay system actor request would still get `Unavailable` (none exists); the replay's header actor stays the system in audit views; the administrator path is covered through the scenario on all three backends, not through the screen.

## Design Notes

The replay's own idempotency record already stores the replay event's cursor tokens in all three stores (it is committed in the same batch as the event), so no new storage or position lookup is needed. `DeletionRefs.command_id` of a replayed request is the cause id (the event's causation), which is exactly the replay key's `key` and `scope_marker` suffix.

## Verification

A8: original exit codes, run-owned logs under `/tmp/b818`, `RUST_LOG=warn`.

**Commands:**
- `cargo fmt --all`; clippy over touched packages with every feature, `-D warnings` -- exit 0
- `cargo test -p ideapot-application` (recovery_replay, recovery_deletion, material_deletion, deletion_progress, conformance) -- exit 0
- `cargo test -p ideapot-adapters --features turso --test turso_recovery_replay --test turso_persistence_conformance`; PG: `--features pg --test pg_recovery_replay -- --include-ignored` -- exit 0
- `cargo xtask verify` -- exit 0
- e2e: the screen is untouched (no web change); run `deletion-audit-flow` on PG and Turso if the web crate changes
- `tickets.py status epic-audit-and-deletion` -- no problems
