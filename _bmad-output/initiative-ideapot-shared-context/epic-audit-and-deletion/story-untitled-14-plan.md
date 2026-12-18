---
title: '8.14 접수되지 않은 삭제 요청으로 복구본의 본문을 지우지 않는다'
type: 'bugfix'
ticket: '14'
created: '2026-12-17'
status: 'done'
baseline_revision: '864354e311220250d7cfc890530c26190ea90f92'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter','edge-case-hunter','verification-gap','intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/epic-audit-and-deletion.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-7-plan.md'
warnings: ['oversized']
deferred:
  - summary: >-
      The CLI's `recovery-check` and `recovery-apply` never see a nonzero `unproven` count in a test, and the inline (CLI) versus detached (server) choice of the recording hook has no deterministic test.
    evidence: |-
      Follow-up review (verification-gap lens): the logic is tested at the application API on memory, Turso and PostgreSQL and `resolution_line` is unit tested; the binary path with a record holding an unproven request needs an object store holding a hand-made record, and a factory-level check of `recording_commit` against `recording_commit_over` needs a recording record port in the adapters crate. The server side is observed by `material-deletion.spec.ts`, the CLI side by `deletion-audit-flow.spec.ts`.
    location: >-
      crates/cli/src/recovery.rs:pending_of; crates/adapters/src/recovery_s3.rs:582
    severity: low
  - summary: >-
      `scripts/pilot-backup.sh` takes a backup without checking the recovery record for unproven deletion requests, so the refusal only shows at restore time.
    evidence: |-
      Gap lens: `backup_recovery_step` runs `recovery-check` without `--with-db`, which prints `unproven=na`. The restore is fail-closed (exit 17, nothing erased or opened) and `recovery-resolve` settles the request, so no text is lost; a backup-time warning needs a script change outside this ticket's acceptance criteria.
    location: >-
      scripts/pilot-backup.sh:264
    severity: low
---

<intent-contract>

## Intent

**Problem:** `RecordingCommitPort` writes a deletion request's recovery effect BEFORE the ledger commit and nothing later says whether the commit happened. A version conflict, a cancelled server function or a failed commit leaves an effect in the record with no event in the ledger. 8.7's replay treats every `MaterialDeletionRequested` effect as an accepted request: `recovery-apply` writes the request into the restored ledger and `erase_restored` removes the text and file bytes, irreversibly, for a request the system never accepted. A backup taken before a request has no event for it, which is not evidence that it was not accepted, and an event a replay creates is not evidence of the original commit.

**Approach:** The record gets a second, content-free fact per deletion request: the confirmed outcome of the ledger commit (`RequestAccepted` after the commit succeeded, `RequestRejected` after a definite refusal). Replay applies a deletion effect that the restored ledger does not hold only when the record proves acceptance; a rejected effect is a noop; an effect with no outcome is unproven, and then the restore neither erases nor opens (exit 17, `pending` counts it, `--require-applied` fails). An operator command resolves unproven requests against the live ledger.

## Boundaries & Constraints

**Always:**

- **Proof of acceptance** for a deletion effect whose request the restored ledger does not hold: only a `RequestAccepted` record for the same cause event id written after the commit succeeded. A `RequestRejected` marker never overrides an `Accepted` one (acceptance is the stronger fact). The cause is the original request event's id; an event a replay wrote is never proof.
- **Skip rules of 8.7 unchanged for committed requests:** the cause event in the restored ledger (`Original`), an earlier replay (`Replayed`), another request already on the material (`ByOtherRequest`), the material absent (`TargetAbsent`) behave exactly as 8.7 accepted, with or without markers. A request with an `Accepted` marker and no ledger event is re-applied and its text and files are removed and confirmed before the restore may open.
- **Unproven = neither erase nor open:** a deletion effect with no ledger event and no marker makes `replay` fail with the existing exit 17 (`replay-failed`) BEFORE any write and before any removal; `recovery-check --with-db` counts it in `pending`, so `--require-applied` exits 16.
- **Write order in the commit hook:** effect (before the commit, as now) → inner commit → marker (after). `Ok` → `Accepted`. `PortError::Conflict`, `NotFound`, `Denied` (the commit applied nothing) → `Rejected`. `PortError::Unavailable` (outcome unknown), a future dropped before the commit returned, or a marker append that fails → no marker (unproven). The commit's own result is returned unchanged; a marker failure never turns a successful commit into an error. Only batches that carry a deletion effect write markers.
- Existing exit codes 10–18, the canonical ledger chain, the ledger codec and every existing record kind (tags 1–10) and golden are unchanged.

**Never:** a distributed transaction or an outbox between the record and the ledger; detaching or spawning the commit so cancellation changes meaning; markers for non-deletion kinds (they restrict only and keep 8.7's over-restricting direction); treating the absence of a ledger event in a backup as non-acceptance; treating a replay-created event as proof; text, titles or digests in a marker; new ledger events; changing 13.18's withdrawal, member-removal, share or approval replay.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected | Error handling |
|---|---|---|---|
| Accepted after the backup | backup before the request; record holds effect + `Accepted` | replay writes the request, `erase_restored` removes text and files, `pending=0`, read opens only then | — |
| Version conflict | commit returns `Conflict`; record holds effect + `Rejected` | restore: noop, original text stays readable, apply exits 0 | — |
| Failed commit (`Unavailable`) | effect, no marker | `replay` exit 17 before any write; text stays; `check --with-db` pending ≥ 1; `--require-applied` 16 | resolve command settles it |
| Cancelled server function | commit future dropped after the effect was written | same as failed commit (unproven) | same |
| Commit succeeded, marker append failed | effect, no marker, event in the live ledger | unproven in a restore of an older backup; `recovery-resolve` finds the cause in the live ledger and writes `Accepted` | — |
| Backup taken after the request | ledger holds the cause | skipped (`Original`) whatever the markers | — |
| Rejected then accepted (same cause) | `Rejected` then `Accepted` markers | accepted wins | — |
| Mixed record: proven + unproven | one proven, one unproven request | replay exit 17 before any write; nothing erased | — |
| Resolve, cause in live ledger | unproven effect | `Accepted` marker appended | — |
| Resolve, cause absent from live ledger | `--writers-stopped` given | `Rejected` appended; without the flag the request stays unresolved (exit 16) | — |

</intent-contract>

## Code Map

Baseline `864354e`.

- `crates/domain/src/recovery.rs` -- add `EffectKind::RequestAccepted = 11` and `RequestRejected = 12` (`from_tag` 11, 12; shape: no topic/share/member/material/account/grant/label/actor fields; only the cause id, `cause_position` optional, `recorded_at`). Constructors `RecoveryEffect::accepted_for(&RecoveryEffect)` / `rejected_for(&RecoveryEffect)` copy `cause_event_id` and `recorded_at` from the intent effect. Module docs: table rows and the in-place codec extension sentence (tags 11 and 12; an older reader rejects them as unknown kinds). Update the unit tests that assert `from_tag(11) == None` and `1..=10`.
- `crates/domain/tests/recovery_golden.rs` -- keep existing goldens; add round trip and shape tests for both new kinds (no new golden bytes unless trivially derived).
- `crates/application/src/recovery_commit.rs` -- `commit`: after `inner.commit` write markers for the batch's deletion effects (Ok → accepted, Conflict/NotFound/Denied → rejected, Unavailable → none), best effort, result returned unchanged. Rewrite the module docs (ordering, the proof, cancellation = unproven).
- `crates/application/src/recovery_replay.rs` -- `Proofs::of(effects)` (cause → accepted/rejected from marker effects); `plan` takes it for the `MaterialDeletionRequested` arm: after the `Original`/`Replayed`/`already_replayed` skips and the `TargetAbsent`/`ByOtherRequest` noops, `Missing` → `Accepted` → apply, `Rejected` only → noop, none → new `Decision::Unproven`. `Reflected` gains `Unaccepted` (durable; nothing to do) and `Unproven` (not durable); `confirm_deletions` classifies with the same rule. `ReplayError::Unproven(usize)` (exit 17, detail names the count only). `replay` first checks every effect without writing and returns `Unproven` when any deletion effect is unproven; `count_pending` counts `Unproven` as pending; a new read-only `count_unproven`. `VerifiedRecord::deletion_head()` is the newest segment holding a deletion effect or a marker (so an expected head admits only a record that reaches the acceptance); `deletion_positions()` keeps listing deletion effects only. Module docs: the "orphaned intent is applied" paragraph is replaced by the proof rule.
- `crates/application/src/recovery_erasure.rs` -- `requests()` skips `Unaccepted`; `Unproven` is an error when `require` and skipped otherwise (replay already refused). `pending_total` unchanged (it already adds `count_pending`).
- `crates/application/src/recovery_resolve.rs` (new, `pub mod` in `lib.rs`) -- `resolve_unproven(record, ledger, effects, writers_stopped) -> Result<Resolution { accepted, rejected, unresolved }, ResolveError>`: for each unproven deletion effect (no marker of either kind), read the effect's material stream from the live ledger; the cause event present → append `Accepted`; absent and `writers_stopped` → `Rejected`; otherwise unresolved. One `append` for all markers; nothing appended when none. Record store errors map to the gate classes.
- `crates/application/src/lib.rs` -- `pub mod recovery_resolve;` and the re-exports next to `recovery_replay`.
- `crates/cli/src/recovery.rs`, `crates/cli/src/main.rs` -- `recovery-resolve [--writers-stopped]` (the live database, the record from env, the undecorated backend; ok line `accepted=<n> rejected=<n> unresolved=<n>`; unresolved > 0 → exit 16 `unapplied`); `recovery-check` ok line adds `unproven=<n>|na`; `recovery-apply` failure on unproven names the count and the resolve command; the command table/usage text lists the new command.
- `crates/application/src/testkit/recovery_replay_scenario.rs` -- `recovery_unaccepted_scenario(fresh)` run by memory, Turso and PG: three triggers through a real `RecordingCommitPort` over a commit port that can return `Conflict`, `Unavailable` or hang until dropped; plus accepted-after-backup. Existing scenarios that build records by hand or use the hook keep working (the hook now writes markers).
- `crates/application/tests/recovery_commit.rs`, `recovery_deletion.rs`, `recovery_replay.rs` and the `material_deletion` conformance transcript -- new cases per the matrix; every test that asserts effect counts or `deletion_head` through the hook accounts for the markers (same transcript on all three backends).
- `crates/adapters/tests/turso_recovery_replay.rs`, `crates/adapters/tests/pg_recovery_replay.rs` -- run the new scenario.
- `e2e/deletion-audit-flow.spec.ts` -- the S5 `recovery-check --with-db` and `recovery-apply` lines assert `unproven=0` (the live stack's accepted request carries its marker).
- `docs/pilot-operations.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- the proof rule, the unproven state, `recovery-resolve`, the residual windows; resolution record for the seam item (8.7 x 8.9) and the two 8.11 leftovers it closes ((a) orphaned request).
- Do not touch: ledger codec and chain (`kernel/hashchain`, `adapters/ledger_codec`), `scripts/*` (ok-line fields are additive; the parsers read named fields), 8.5/8.6 removal services, 13.18 non-deletion replay arms.

## Tasks & Acceptance

**Implementation agents edit files only (CONVENTIONS `Delegated edits`): no cargo, compiler, formatter or test runs.**

**Execution:**
- [x] `crates/domain/src/recovery.rs`, `crates/domain/tests/recovery_golden.rs` -- two marker kinds, constructors, tests
- [x] `crates/application/src/recovery_commit.rs` -- markers after the commit
- [x] `crates/application/src/recovery_replay.rs`, `recovery_erasure.rs` -- proof rule, `Unproven`, `Unaccepted`, `count_unproven`, `deletion_head`
- [x] `crates/application/src/recovery_resolve.rs`, `lib.rs`; `crates/cli/src/recovery.rs`, `main.rs` -- resolve command and ok-line fields
- [x] testkit scenario, application tests, conformance, Turso and PG tests, e2e assertion
- [x] docs and `deferred-work.md`

**Acceptance Criteria:**

- **AC1 (version conflict):** Given a deletion request whose commit returns `Conflict`, when the record is restored over a database that holds the material and `recovery-apply` runs, then the material's text is still stored and readable, no request event is written and apply exits 0.
- **AC2 (cancelled and failed):** Given a request whose commit future was dropped, or whose commit failed with `Unavailable`, when `replay` runs, then it fails with exit 17 before any write, nothing is erased and `recovery-check --with-db` reports `pending` ≥ 1 and `unproven` ≥ 1 (`--require-applied` exits 16).
- **AC3 (accepted after the backup):** Given an accepted request (effect + `Accepted`) absent from the backup, when apply runs, then the request is written, text and file bytes are removed and confirmed, and `pending` is 0 only then; a committed request behaves as 8.7 accepted on memory, Turso and PostgreSQL.
- **AC4 (no false proof):** Given a restored ledger that holds only an event a replay created, or a backup with no event, when proof is needed, then neither counts as proof.
- **AC5 (resolution):** Given unproven requests and a live ledger, when `recovery-resolve` runs, then causes present in the live ledger get `Accepted`, absent ones get `Rejected` only with `--writers-stopped`, and a following apply behaves per AC1/AC3.
- **AC6 (end to end):** the deletion e2e specs pass on PG and Turso with `unproven=0`.

## Implementation Notes

Edit-only agent; nothing was compiled, formatted or run. Decisions the plan left open:

- `EffectKind::is_outcome()` (domain) names the two marker kinds; the hook, the replay loops, `deletion_head` and `resolve_unproven` use it instead of listing tags. `RecoveryEffect::accepted_for` / `rejected_for` set `cause_position: None` and copy only `cause_event_id` and `recorded_at`.
- Replay: an outcome effect is never counted in `ReplayReport` (the loops of `replay` and `count_pending` skip `is_outcome()` effects; `plan` still returns `Skipped` for one so its `match` is exhaustive). `Proofs::of(effects)` is built from the effects handed in; `MaterialLedger::reflected` takes it, so `plan` and `confirm_deletions` classify with one rule (`Original`/`Replayed`/`ByOtherRequest`/`TargetAbsent` first, then accepted → `Missing`, rejected only → `Unaccepted`, neither → `Unproven`). An accepted receipt wins over a rejected one in either order.
- `replay` preflights with `unproven_causes` (deletion effects only, distinct cause ids, no write) and returns `ReplayError::Unproven(n)` before the first write; a `Decision::Unproven` met later in the loop (state changed under the run) returns `Unproven(1)`. `count_pending` counts `Unproven` as pending; `count_unproven` counts distinct causes, so a retried request whose effect was appended twice is one request. `Reflected::Unaccepted` is durable, `Unproven` is not.
- `recovery_erasure::requests`: `Unaccepted` is skipped (nothing to remove), `Unproven` is `ReplayError::Unproven(1)` when `require` and skipped otherwise.
- `VerifiedRecord::deletion_head()` is computed from the segments directly (newest segment holding a deletion effect or an outcome); `deletion_positions()` still lists deletion effects only, so a position's own head is the effect's segment and `deletion_head` is later when a receipt follows.
- Hook: the intents of a batch are the `MaterialDeletionRequested` effects; the outcomes are appended in one `append` after the inner commit, `let _ =` on the result. A batch without a deletion effect never writes an outcome.
- `recovery-resolve`: `recovery_resolve::resolve_unproven(record, ledger, effects, writers_stopped)`; "no marker of either kind" is the unsettled test, only an event whose own `header.event_id` equals the cause (and is a `MaterialDeletionRequested`) counts as committed, an effect without a material id stays unresolved. `ResolveError::{Record(GateError), Ledger(PortError)}`; a ledger failure prints the class `unavailable` (15) with a fixed text. The CLI prints the ok line only when `unresolved=0`; with unresolved requests it exits 16 `unapplied` and the counts are in the detail (outcomes already decided in that run are written before the exit). `record_error` in `recovery_replay.rs` became `pub(crate)` for it.
- CLI: `recovery-apply` computes `unproven=` after `restore_apply` (it is 0 on success by construction; the field is the contract the e2e reads); the exit-17 detail on `Unproven` gets the fixed hint to run `recovery-resolve`; `recovery-check --require-applied` (16) names the unproven count when it is above 0.
- Golden: `recovery_unknown_next_kind.hex` changed from tag 11 to tag 13 (byte `0b` → `0d` after the effect count) because tag 11 is now a known kind; no other golden bytes changed. The vector name and its expectation (`UnknownKind(13)`) were updated in `recovery_golden.rs`.
- Tests whose counts now include receipts: `crates/server/tests/material_deletion_access.rs` (4, +2, +4, +2), `crates/application/tests/deletion_connectors.rs` (+2), the `material_deletion` conformance transcript (receipts=1 and the failure/recovery lines; shared code, so the three backends stay equal), `recovery_deletion.rs` (`record_of`, positions, the head test), `recovery_replay_scenario.rs` (`recovery_deletion_scenario`). New: `recovery_unaccepted_scenario` (memory, Turso, PostgreSQL), hook cases in `recovery_commit.rs`, unproven/rejected/accepted cases in `recovery_deletion.rs`, marker unit and golden tests in the domain crate.
- Changed spec: `e2e/deletion-audit-flow.spec.ts` only (S5 asserts `unproven=0` on the `recovery-check --with-db` and `recovery-apply` lines).
- Not touched: `scripts/*` (the new ok-line field is additive), the ledger codec and chain, 13.18's non-deletion replay arms.
- Review patches (orchestrator, after the first review pass): (1) the hook asks the inner port for the batch's idempotency receipt after a commit error: a receipt means the commit landed (`RequestAccepted` whatever the error), no receipt plus `Conflict`/`NotFound`/`Denied` means `RequestRejected`, anything else no outcome (the deterministic cause id of a retried command made a late-landing first attempt able to turn a retry's `Conflict` into a false refusal); (2) `resolve_unproven` re-reads a request that carries only a `RequestRejected` and appends `RequestAccepted` when the live ledger holds the event (a wrong `--writers-stopped` is correctable); (3) a failed outcome append logs a count-only warning; (4) `recovery-apply`'s ok line no longer carries `unproven=` (it was 0 by construction) and the e2e checks `recovery-resolve` on the live stack instead; (5) `resolution_line` in the CLI is unit tested; (6) docs: probe rule, correction by acceptance, older builds reject tags 11 and 12. Hook tests for the probe and for `NotFound`/`Denied`, and a scenario step for the correction, were added.
- Mutations checked after the first implementation: treating an unproven request as accepted fails 4 of 23 `recovery_deletion` tests; treating a refused request as accepted fails 1; both restored.
- Found by the PG compose run (not by any unit test): with the outcome appended inline after the ledger commit, `material-deletion.spec.ts` failed intermittently (2 of 16 repeated runs, 4 of 7 in the full order; the same specs passed 13 of 13 on the baseline worktree). The row appears and reads its progress as soon as the commit is visible; the removal runs after the commit returns, so the extra record-store round trips between the commit and the removal let a read see "Removing, not confirmed yet" and the row reads progress only when it appears and on a check. The server therefore writes outcomes from a task of its own (`RecordingCommitPort::with_detached_outcomes`, wired in `recovery_s3::recording_commit_over`; the CLI's `recording_commit` stays inline so a short-lived command waits for it). After that, 16 of 16 repeated runs and the three deletion specs passed on PG (13 of 13) and Turso (13 of 13). A side effect worth keeping: an outcome now survives a caller cancelled right after the commit. Detaching only the outcome step does not detach the commit, so cancellation of the commit keeps its meaning.
- Docker build caches share `/src/target` between worktrees: running the baseline worktree's compose build first made a later build of this tree reuse the baseline's older domain artifacts (a content-identical `COPY` layer kept the older mtimes); touching the files does not bust the layer, a content change does (here a documentation sentence this ticket needed anyway).

## Plan Change Log

## Review Triage Log

### 2026-12-17 — Review pass
- verdicts: 25 rows — high 0, medium 4, low 18, false 3, maybe-false 0 (the last three rows are my own observation and two divergences from the descriptive intent-alignment lens, triaged for completeness; rows that name two lenses, and the repeats of the first two rows, share one root cause and one route)
- findings:
  - `[medium]` `[patch]` A conflict on a retry can record a false refusal (blind 1; edge 1; edge claim 7) — the cause id of a deletion request is derived from the command id, so a retry carries the same cause as a first attempt whose commit landed late after a cancellation; its `Conflict` would write `RequestRejected` for an accepted request and a later restore from an older backup would skip the deletion. The hook now reads the batch's idempotency receipt (written in the ledger transaction) after any error: receipt present → `RequestAccepted`, absent and a refusing class → `RequestRejected`, else none; tests `an_error_after_the_commit_landed_is_an_acceptance_not_a_refusal`, `a_refusal_that_applied_nothing_is_a_rejection_for_every_refusing_class`, `an_unavailable_commit_that_left_no_receipt_stays_unproven`.
  - `[medium]` `[patch]` A wrong `RequestRejected` can never be corrected (blind 2; edge 2; edge claim 8) — `resolve_unproven` treated any outcome as settled. It now treats only `RequestAccepted` as settled and appends `RequestAccepted` for a refused request whose event is in the live ledger; a refusal the ledger agrees with is left alone; scenario step `wrong` in `recovery_unaccepted_scenario`.
  - `[low]` `[patch]` Docs and `deferred-work.md` contradict each other on whether a refusal is final (blind 3) — rewritten after the correction above: an acceptance always wins and a repeat of `recovery-resolve` corrects a wrong refusal.
  - `[low]` `[reject]` `--writers-stopped` leaves no audit trail (blind 4) — an actor or reason field would be a codec change for operator bookkeeping; the marker is append-only evidence in a hash-chained record and the assertion is documented as the operator's; a wrong one is now correctable.
  - `[low]` `[patch]` The outcome-append failure is silent (blind 5) — a count-only `tracing::warn!` (no ids, no store detail) is written when an outcome could not be appended.
  - `[low]` `[patch]` The in-place codec extension has no rollback note (blind 6) — the operations doc now says an older build rejects tags 11 and 12 (exit 12) and not to roll the binary back after a receipt was written; the extension itself stays (plan Assumption: no real installation's record exists).
  - `[low]` `[patch]` `recovery-apply`'s `unproven=` is always 0 and costs a pass (blind 7) — removed from the apply ok line and its e2e assertion; `recovery-check` keeps it (it is the field that can be nonzero).
  - `[low]` `[reject]` "Before any write" is not guaranteed when state changes during the replay (blind 8) — the preflight and the loop run on an offline restore (the restored instance is closed until the gate passes); the mid-loop `Unproven(1)` is a defensive refusal of a state that cannot occur there, and it only stops, never writes for the unproven request.
  - `[low]` `[reject]` Replay reads the database twice (blind 9) — the restore is a one-off offline step on a small record; a shared classification pass would add a second plan type for no observable gain.
  - `[medium]` `[patch]` No CLI-level test of `recovery-resolve` and the new fields (blind 10; gap 1) — the exit-16 rule and the ok line moved into `resolution_line` with two unit tests (counts and flag in the detail, 16 `unapplied`); the e2e deletion flow now runs `recovery-resolve` on the live stack (exit 0, `accepted=0 rejected=0 unresolved=0`), which exercises the flag parsing, the gate, the backend open and the call; `recovery-check --with-db`'s fields are read by the same flow. A record holding an unproven request is driven through the application API on three backends, not through the binary: that needs an object store holding a hand-made record.
  - `[false]` `[reject]` The plan's bookkeeping is unfinished (blind 11) — the record is written at finalization; boxes are ticked and the sections filled in this pass.
  - `[low]` `[reject]` Running `recovery-resolve` twice at once is not documented (blind 12a; edge 6) — a duplicate outcome is harmless (an acceptance wins, a repeated refusal changes nothing) and the second run finds nothing to settle.
  - `[low]` `[reject]` No exit-15 row for ledger read failures in `recovery-resolve` (blind 12b) — exit 15 is the existing class for an unreachable store and the table already lists it for every `recovery-*` command.
  - `[low]` `[reject]` `deletion_head` semantics changed, old expected heads are stale (blind 12c) — an old head names an older segment and still passes `--expected-head` (the check is "not older than"); it just does not require the receipt, which the docs say.
  - `[false]` `[reject]` A material with no stream in the live ledger aborts the whole resolution (edge 3) — `load_events` returns an empty stream for an unknown id (the memory port, and the replay's own `TargetAbsent` path relies on the same call).
  - `[false]` `[reject]` A deletion effect without a material id can never be settled (edge 4) — the codec shape for kind 10 requires a material and decoding rejects any other shape, so a decoded effect always has one.
  - `[low]` `[reject]` `pending` counts effects and `unproven` counts causes, so they can differ for a retried request (edge 5) — both are nonzero for the same request, which is all `--require-applied` and the hint use; 8.7 rejected the same informational difference.
  - `[low]` `[patch]` The `NotFound` and `Denied` arms of the hook are not exercised (gap 2) — covered by `a_refusal_that_applied_nothing_is_a_rejection_for_every_refusing_class`.
  - `[low]` `[defer]` `pilot-backup.sh` takes a backup without checking the record for unproven requests (gap 3) — the restore side is fail-closed, so nothing is erased or opened; a backup-time warning is a script change outside this ticket's acceptance criteria (frontmatter `deferred`).
  - `[low]` `[reject]` A partly resolved run prints no ok line (gap 4) — the counts are in the exit-16 detail and the written outcomes are not lost; a second run settles the rest.
  - `[medium]` `[patch]` The plan states that `Conflict`/`NotFound`/`Denied` mean the commit applied nothing (edge claim 7) — same root cause as the first row: the sentence is now qualified by the receipt probe (the code is the fix; the plan's intent contract is not edited).
  - `[low]` `[reject]` Resolve may append a refusal for a cause a live hook just accepted (edge 6) — an acceptance wins in every restore, so the later refusal changes nothing.
  - `[low]` `[reject]` A retry's idempotent re-commit returns the first receipt and the hook marks that attempt's cause `RequestAccepted` (own observation while reading `commit_memory`) — the marked cause is the twin of an accepted request (same material, same person), re-applying it restores the same restriction; the service looks the key up under the command guard before it commits, so the path needs a lookup miss followed by a landed commit.
  - `[low]` `[reject]` Records written before this change restore as unproven (intent lens) — intended and documented: nothing is erased or opened until `recovery-resolve` settles them.
  - `[low]` `[reject]` One unproven request blocks the restore of every proven request in the same record (intent lens, the "mixed record" row) — the epic Assumption (2026-12-17): unknown outcome means neither erase nor open the copy.
- Intent-alignment lens: descriptive. Its divergences: the diff implements the receipt-in-record reading and keeps the live-ledger reading as the operator tool `recovery-resolve`; the cancelled-function and failed-commit triggers leave the text intact by refusing the restore (exit 17) rather than letting it complete, as the epic Assumption directs, so only a definite refusal lets a restore finish with the text kept; the three triggers are produced by fault-injecting commit ports (`Conflict`, `Unavailable`, a future dropped inside the commit), not by a real concurrent conflict or a cancelled web handler; the CLI binary is exercised end to end only on the happy path (e2e), the unproven paths run at the application API on memory, Turso and PostgreSQL; the hook needs a crash-free outcome append, and a crash between commit and receipt leaves an accepted request unproven (documented residual window).

### 2026-12-18 — Follow-up review pass (after the patches above and the detached outcome task)
- verdicts: 24 rows — high 0, medium 0, low 21, false 3, maybe-false 0 (rows marked `carried` repeat a row of the first pass, same claim and the code still reads as it did; the intent-alignment lens was descriptive)
- findings:
  - `[low]` `[reject]` Unproven requests pile up and only a writer stop clears them (blind 1) — a cancelled request is unproven by design and the epic Assumption forbids guessing; `recovery-resolve` settles every request the live ledger holds without stopping anything, and only a request absent from the ledger needs the operator's statement that no commit is in flight; this costs a maintenance window only on the disaster-restore path.
  - `[low]` `[reject]` A late-landing cancelled first attempt after a retry's receipt lookup missed can still leave a false `RequestRejected` (blind 2; edge 7) — it needs a cancelled DB transaction still pending after a whole retry round trip and a retry `Conflict` for another reason; `recovery-resolve` corrects it (acceptance wins), as documented in the residual window (b).
  - `[false]` `[reject]` The plan is inconsistent after the patches (blind 3; edge claims 10–12) — the intent contract is read-only; the changes are recorded in Implementation Notes and the first triage log; the Plan Change Log is for `bad_plan` loopbacks and there were none.
  - `[false]` `[reject]` The post-review changes were never re-reviewed (blind 4) — this pass is that review, over the final diff.
  - `[low]` `[reject]` Nothing drains detached outcome tasks at shutdown (blind 5; edge 2) — a process that stops in the milliseconds between the commit and the write leaves the request unproven, which restores fail closed and `recovery-resolve` settles; the server holds the hook as `Arc<dyn CommitPort>`, so a drain needs a new port method for that window; documented in the residual windows.
  - `[low]` `[reject]` The inline (CLI) path loses the outcome when its future is dropped during the lookup or append (blind 6; edge 1) — a one-shot command is not cancelled; the server path is detached for that reason.
  - `[low]` `[reject]` `tokio::spawn` panics outside a runtime (edge 3) — the detached mode is wired only in the server, which always runs on Tokio; a fallback would guard a state that cannot occur there.
  - `[low]` `[reject]` The exit-16 text of `recovery-resolve` does not depend on the flag, and the no-material case counts as unresolved (blind 7; edge 6) — a decoded deletion effect always names a material (carried from the first pass), so the flag text is accurate whenever the command can print it.
  - `[low]` `[reject]` Outcome effects are not validated against their intents (blind 8) — an outcome only matters for an intent with the same cause id; a stray one is ignored by `Proofs`, and the hash chain already proves the record is what was written.
  - `[low]` `[defer]` The CLI never sees a nonzero `unproven` count in any test (blind 9; gap 3) — `carried` from the first pass in part (`resolution_line` is unit tested); the `pending_of` ordering and the `check` hint are formatting over `count_unproven`, which three backends test; driving a record with an unproven request through the binary needs an object store holding a hand-made record (frontmatter `deferred`).
  - `[low]` `[defer]` `scripts/pilot-backup.sh` does not check for unproven requests, and the runbook does not enforce `recovery-resolve` before a backup (blind 10) — `carried` (first pass gap 3).
  - `[low]` `[reject]` `deletion_head` changed meaning and old stored heads are weaker (blind 11; edge 8) — `carried`: an old head still passes `--expected-head` and the docs say the new head reaches the receipt; an operator who wants the stronger guarantee takes the next `recovery-check`'s head.
  - `[low]` `[reject]` `pending` and `unproven` come from two passes and count effects and causes (blind 12; edge 5) — `carried` (first pass edge 5); both are informational and nonzero for the same state.
  - `[low]` `[reject]` The preflight runs the full plan and reads twice (blind 12) — `carried` (first pass blind 9).
  - `[low]` `[reject]` `Unproven(1)` can appear after writes when the state changes mid-loop (edge 4) — `carried` (first pass blind 8): the restore is offline.
  - `[false]` `[reject]` A deletion effect without a material id can never be settled (edge 6) — `carried`.
  - `[low]` `[reject]` The golden `recovery_unknown_next_kind.hex` changed although the plan says goldens are unchanged (edge claim 9) — true and unavoidable: tag 11 became a known kind, so the unknown-kind vector moved to tag 13; no other golden byte changed. Recorded in Implementation Notes; a plan edit is not the fix.
  - `[low]` `[reject]` The e2e asserts `unproven=0` on `recovery-check` only and runs `recovery-resolve` instead of asserting on `recovery-apply` (edge claim 11) — the apply line lost the always-zero field in the first pass; recorded in Implementation Notes.
  - `[low]` `[reject]` The receipt probe is verified on the memory ledger only (gap 1) — the hook calls the same `lookup_idempotent` with the batch's own key and digest that every command's receipt replay uses on Turso and PostgreSQL, covered by the persistence conformance suites; the fault scenario on those backends exercises the no-receipt side.
  - `[low]` `[defer]` The inline/detached choice of `recording_commit` and `recording_commit_over` has no deterministic test (gap 2) — the server side is covered by `material-deletion.spec.ts` (16 of 16 repeated and the full order on PG and Turso), the CLI side by `deletion-audit-flow.spec.ts` seeing `unproven=0` after its CLI request; a factory-level check needs a recording record port in the adapters crate (frontmatter `deferred`).
  - `[low]` `[reject]` `record_state` filters out outcome effects (gap other) — its result is the same either way: a request the ledger lacks is not durable as `Missing` or `Unproven`.
  - `[low]` `[reject]` The contract still says `Unavailable` writes no marker (gap other; edge claim 10) — `carried`: the receipt probe qualifies it, recorded in the first triage log and Implementation Notes.
  - `[low]` `[reject]` Records written before this change restore as unproven (intent lens) — `carried`.
  - `[low]` `[reject]` Only a definite refusal lets a restore complete with the text kept; one unproven request blocks every proven one (intent lens) — `carried`: the epic Assumption.
- Intent-alignment lens: descriptive, the same readings as the first pass. The additions: a cancellation after the inner commit landed and before the hook's outcome step is covered by the detached task in the server and by reasoning, not by a test; the server crate tests only changed their effect counts; the conformance transcript shows the hook writes receipts on all backends, not that a restore preserves text (the scenario shows that).

## Auto Run Result

**Done.**
- **Scope:** a restore no longer erases a deletion request that nobody proved was accepted. The recovery record keeps a content-free outcome per deletion request (`RequestAccepted` after the ledger commit succeeded or the ledger holds the batch's idempotency receipt, `RequestRejected` after a refusal that applied nothing); a deletion effect the restored ledger lacks is applied only with an acceptance, is a no-op with only a refusal, and is unproven with neither: `recovery-apply` then exits 17 before any write or removal and `recovery-check --with-db` counts it in `pending` and `unproven` (`--require-applied` 16). `recovery-resolve [--writers-stopped]` settles unproven requests against the live ledger and corrects a refusal the ledger contradicts. Requests the restored ledger holds (a backup taken after the request, an earlier replay, another request, an absent material) behave as 8.7 accepted.
- **Mechanism chosen:** a commit receipt in the record, appended after the ledger commit (codec tags 11 and 12, cause id and stamp only). Rejected alternatives (record after commit, one transaction, live-ledger-only proof, a ledger event as receipt, detaching the commit, unknown as accepted or as refused, receipts for every restriction kind) are in Design Notes.
- **Files changed:** domain `recovery.rs` (kinds 11, 12, `is_outcome`, `accepted_for`/`rejected_for`), tests `recovery_golden.rs` and the `recovery_unknown_next_kind.hex` golden (tag 11 is now known, the vector moved to 13); application `recovery_commit.rs` (outcome after the commit, receipt probe, optional detached outcome task), `recovery_replay.rs` (`Proofs`, `Reflected::{Unaccepted, Unproven}`, `ReplayError::Unproven`, `count_unproven`, `deletion_head` over receipts), `recovery_erasure.rs`, `recovery_resolve.rs` (new), `lib.rs`, testkit `recovery_replay_scenario.rs` (`recovery_unaccepted_scenario`) and the `material_deletion` conformance transcript, tests `recovery_commit.rs`, `recovery_deletion.rs`, `recovery_replay.rs`, `deletion_connectors.rs`; adapters `recovery_s3.rs` (server hook detached, CLI inline), tests `turso_recovery_replay.rs`, `pg_recovery_replay.rs`; cli `main.rs`, `recovery.rs` (`recovery-resolve`, `unproven=` on `recovery-check`); server test `material_deletion_access.rs`; e2e `deletion-audit-flow.spec.ts`; `docs/pilot-operations.md`; `deferred-work.md`; this plan.
- **Review breakdown:** first pass 25 rows (4 medium patched in 3 entries, 5 low patched, 1 deferred, the rest rejected with reasons); follow-up pass over the final diff 24 rows (no high, no medium, 2 deferred, the rest rejected or carried). Patches by verdict: medium 3 entries (false refusal on a conflicting retry, uncorrectable refusal, CLI glue untested), low 5. Deferred 2 items (backup-time unproven check; CLI nonzero `unproven` and factory wiring tests). Every rejected finding and its reason is in the log above.
- **Follow-up review recommended:** false. The first pass patched three medium entries, so a follow-up was owed; it ran in this run over the final diff (including the receipt probe, the correction in resolve and the detached outcome task) and patched nothing.
- **Verification (after the last code edit, `RUST_LOG=warn`, logs under `/tmp/b814`):** `cargo fmt --all -- --check` exit 0; `cargo clippy -p ideapot-domain -p ideapot-application -p ideapot-adapters -p ideapot-cli -p ideapot-server -p ideapot-web --features ideapot-adapters/pg,ideapot-adapters/turso,ideapot-adapters/s3,ideapot-adapters/local_fs,ideapot-web/server,ideapot-server/server --all-targets -- -D warnings` exit 0; application `recovery_commit recovery_deletion recovery_replay material_deletion deletion_blobs deletion_dependents deletion_connectors deletion_completion deletion_progress persistence_conformance breadth_depth claim_drafts premise_links wording_clarification individualized_questions` exit 0; `cargo test -p ideapot-domain` exit 0; `cargo test -p ideapot-cli` exit 0; adapters `--features s3,local_fs --lib recovery_s3` exit 0; Turso `turso_recovery_replay turso_persistence_conformance` exit 0 (15 + 3 passed); PostgreSQL 18.6 `pg_recovery_replay pg_persistence_conformance -- --include-ignored` exit 0 (6 + 3 passed, the unaccepted scenario and the `material_deletion` conformance among them); server `material_deletion_access material_deletion_progress_access` exit 0; `cargo xtask verify` exit 0 (ALL GUARDS PASSED). Compose e2e on a run-owned env file and project names, one stack at a time and torn down afterwards: PG `deletion-audit-flow deletion-dependents material-deletion` 13 of 13 passed with `check:helpers`, `check:helpers:self-test`, `typecheck` and `typecheck:self-test` in the container (exit 0); Turso 13 of 13 (exit 0); before the detached outcome task the same PG specs failed intermittently (4 of 13, then 2 of 16 repeated), and after it 16 of 16 repeated passed. Mutations: treating an unproven request as accepted fails 4 of 23 `recovery_deletion` tests, treating a refused one as accepted fails 1; restored.
- **Residual risks:** an accepted request whose receipt was never written (a crash or a stop between the commit and the receipt task, a failed append) restores as unproven until `recovery-resolve` settles it, and a record written before this change restores as unproven; `--writers-stopped` is an operator assertion (a wrong one is corrected by a rerun); one unproven request blocks the restore of every proven one in the same record (the epic Assumption); the triggers are exercised with fault-injecting commit ports and a dropped future, not a real concurrent conflict or a cancelled web handler; the CLI binary is exercised end to end only on the happy path; a backup is taken without checking for unproven requests; the codec was extended in place (an older build rejects tags 11 and 12); the review lenses and the implementation ran as `omp -p` children.

## Design Notes

**Chosen proof: a commit receipt in the record, written after the commit succeeded.** The ledger commit is the only authority on acceptance and it lives in another store, so the record keeps the confirmed outcome as its own fact, appended through the same verified read-back as an effect. Restore needs nothing but the record and the restored database, which is all a disaster restore has.

**Why unknown stays unknown:** a dropped future or an `Unavailable` commit may or may not have committed; the hook cannot find out and a drop guard cannot await. Guessing either way is wrong: "unaccepted" leaves an accepted deletion unapplied, "accepted" erases text irreversibly. So the state is unproven and the restore refuses to erase or open until `recovery-resolve` settles it from the live ledger.

**Rejected alternatives:**
- Write the effect only after the commit: removes the fail-closed property of 13.18 (a record outage no longer blocks the restriction) and a crash between commit and record loses an accepted deletion from every backup that predates it.
- One transaction for record and ledger: the record is an object store, the ledger a database; an outbox is a new moving part and the epic's assumption excludes it.
- Restore consults only the live ledger: a disaster restore has no live ledger, only the rolled-back database; kept as the resolution tool, not as the proof.
- A ledger event as the receipt: changes the canonical chain and the ledger codec.
- Detaching the commit from the caller so a cancellation cannot leave it unknown: changes cancellation semantics of every restricting command and needs a runtime in the application crate.
- Treating unknown as accepted (8.7) or as rejected: see above.
- Markers for every restriction kind: the other kinds only restrict and are recoverable; over-restriction there is the accepted direction. Deletion is the one irreversible effect.

**Compatibility:** the codec extension is in place (tags 11, 12), valid because no real installation's record exists yet (epic Assumption 2026-12-17; the pilot data entry stays closed). An older reader rejects the new tags as unknown kinds. Records written before this change hold deletion effects without markers; they restore as unproven and are settled with `recovery-resolve`.

**Residual windows:** a crash after a successful commit and before the marker leaves an accepted request unproven (settled by resolve or by any later backup that holds it); `recovery-resolve --writers-stopped` is an operator assertion that no commit is in flight. The server writes the marker from a task of its own right after the commit (see Implementation Notes: an inline append made the row read its progress before the stored text was removed), so a process that stops in that instant also leaves the request unproven.

## Verification

A8: original exit codes, run-owned logs under `/tmp/b814`, `RUST_LOG=warn`.

**Commands:**
- `cargo fmt --all` then clippy over the touched packages with every feature, `-D warnings` -- exit 0
- `cargo test -p ideapot-domain --test recovery_golden` and the `recovery` unit tests; `cargo test -p ideapot-application` (recovery, deletion, conformance targets) -- exit 0
- `cargo test -p ideapot-adapters --features turso --test turso_recovery_replay --test turso_persistence_conformance`; PG: `--features pg --test pg_recovery_replay --test pg_persistence_conformance -- --include-ignored` against the compose PostgreSQL -- exit 0
- `cargo test -p ideapot-cli`; `cargo xtask verify` -- exit 0
- e2e: `deletion-audit-flow`, `material-deletion`, `deletion-dependents` specs on PG and Turso, with `npm run check:helpers` and typecheck -- exit 0
- `tickets.py status epic-audit-and-deletion` -- no problems
