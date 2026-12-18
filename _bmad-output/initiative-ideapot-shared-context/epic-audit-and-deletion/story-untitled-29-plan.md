---
title: '8.29 실제로 재생되는 접수 기록만 삭제의 내구 증거로 삼는다'
type: 'bugfix'
ticket: '29'
created: '2026-12-18'
status: 'done'
baseline_revision: 'de236a88d7fe0e8a3693c7048fa77182b12c474a'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: true
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-ai-28-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** The completion judgement (`record_state`, 8.8) calls a deletion request durable when the recovery record holds *any* deletion effect of the material that the live ledger reflects, including another request's refused effect (`ByOtherRequest`) and a request whose acceptance the record never received, while a restore of an older backup (`replay`, 8.14) applies a request only when the record holds that very request's `RequestAccepted`. The two read different evidence (R3). The runbook also tells the operator to skip `recovery-resolve` when the live `unproven` is 0, though a commit whose outcome task was lost leaves the record without its acceptance and an older retained backup then refuses replay (R4). The outcome codec accepts `cause_position` on tags 11/12 although they carry only cause id and timestamp (R5).

**Approach:** Judge durability from the same proof the replay uses: the request's own effect plus its `RequestAccepted` in the record, with the accept segment as the evidence position. Settle committed-but-unrecorded acceptances against the live database before every backup (no new counter). Reject a nonempty `cause_position` on outcome kinds at decode and import.

## Boundaries & Constraints

**Always:**
- Completion and replay share one acceptance proof: durable iff the record holds the request's own deletion effect (the cause of the live request event, or of the replayed request's causation) and a `RequestAccepted` for that cause, and the ledger reflects the request.
- The evidence position (`RecordState::Durable::sequence`) is the segment holding that `RequestAccepted`.
- A pre-backup `recovery-resolve` writes `RequestAccepted` only for a request whose event is in the live ledger; it never writes `RequestRejected`, so an unclear request stays unproven and `--accept-unproven-deletions` still never turns one into an acceptance.
- Tags 11/12 keep exactly cause id and timestamp; every other kind keeps its current shape, including a `cause_position` where it is allowed.

**Never:**
- No new unaccepted counter, wire, migration, or event change. No guessing of a past acceptance from a restored copy. No change to `recovery-resolve` semantics, the replay decision table, or the backup refusal rule for `unproven` above 0.
- Do not start 8.30-8.34.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| A refused, B accepted | live ledger holds B's request; record prefix = A intent + A `RequestRejected` | B's status is `record-not-durable`; replaying the prefix on a pre-request backup leaves the material readable | n/a |
| B's outcome missing | record holds B's intent, no `RequestAccepted` | not durable (`NotAccepted`); replay on a pre-request backup is `Unproven` | n/a |
| B accepted | record holds B intent + `RequestAccepted` | `Durable` with the sequence of the accept segment; replay on a pre-request backup erases | n/a |
| Lost outcome, then resolve | commit landed, outcome task lost, live `unproven=0` | `recovery-resolve` writes the acceptance (accepted=1); the same record then replays the deletion on the older backup | n/a |
| Backup | writers stopped | `recovery-resolve` (acceptance only, no `--writers-stopped`) runs before the checks; exit 0 or 16 continue, other exits abort with nothing kept | unresolved requests still hit the `unproven` rule |
| Outcome shape | tag 11 or 12 with `cause_position=Some(1)`, correct digest | `Segment::decode` is `BadShape`; `chain_from_files` is `Invalid`, nothing imported | `BadShape` |

</intent-contract>

## Code Map

- `crates/application/src/services/deletion_completion.rs` -- `record_state` (l.~375-415): filters effects to the material (drops outcomes), takes any confirmation whose `request_event_id` is the live request, so `ByOtherRequest` of another cause counts, and reports the intent's segment. `RecordState` enum (l.~129).
- `crates/application/src/recovery_replay.rs` -- `Proofs`, `MaterialLedger::reflected`, `confirm_deletions` (the shared judgement; keep), `VerifiedRecord` (l.~190-250: add the accept-segment lookup beside `deletion_positions`).
- `crates/cli/src/deletion.rs` l.~220 -- the closed string per `RecordState`; add the new variant's token.
- `crates/domain/src/recovery.rs` -- `RecoveryEffect::shape_ok` (l.~237), decode check l.~689, tests near l.1160-1250 (`a_commit_outcome_with_any_other_field_does_not_decode`).
- `scripts/pilot-backup.sh` -- `backup_recovery_step` (l.~277) and `gate_selftest` (fake `docker` case table, `backup_scenario`, `first_line`).
- `docs/pilot-operations.md` l.~285-300 (backup steps), l.~641-650 (`recovery-resolve`), l.~330-340 (self-test paragraph).
- Tests: `crates/application/tests/deletion_completion.rs` (`World`, `Case::text`, `deletion_effect`, `w.status`, test `the_recovery_record_must_hold_the_effect_and_the_ledger_must_reflect_it` pins the "other cause is Durable" behavior that R3 refutes), `crates/application/tests/recovery_deletion.rs` (`World::register/request`, `accepted_deletion`, `replay`, `count_unproven`), `crates/application/tests/recovery_replay.rs` (`chain_from_files` import cases l.~1126-1162).
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 8.28 section is the format; add 8.29; fix claims about the record state or the backup steps if any.
- Do not change: `recovery_commit.rs`, `recovery_resolve.rs` semantics, replay `plan`, wire, adapters.

## Tasks & Acceptance

Stage rule: do Stage 1 only (tests, no production change) until `## Implementation Notes` records the red run; the orchestrator runs every compiler and test. Stage 2 follows.

**Execution:**
- [ ] Stage 1: `crates/application/tests/deletion_completion.rs` -- tests named `recovery_evidence_*`: (a) record = A intent + A `RequestRejected` only, live request B: status not `Durable`, blocker `RecordNotDurable`; (b) record holds B intent without acceptance: not durable; (c) full record: `Durable` whose sequence is the accept segment (differs from the intent segment); update the old "other cause is Durable" assertion to not durable.
- [ ] Stage 1: `crates/application/tests/recovery_deletion.rs` -- `recovery_evidence_*`: the prefix (A intent + A rejected) replayed on a pre-request backup leaves the text readable; after B intent + acceptance the same record erases; lost-outcome scenario: live ledger holds the request, record holds the intent only, `count_unproven` on the live ports is 0, replay on the older backup refuses `Unproven(1)`, `resolve_unproven(.., writers_stopped=false)` writes accepted=1, then the replay on the older backup erases; an unresolved request (absent from the ledger) stays `Unproven` without `--writers-stopped`.
- [ ] Stage 1: `crates/domain/src/recovery.rs` tests `recovery_outcome_*` -- tags 11 and 12 with `cause_position=Some(1)` fail `shape_ok` and decode `BadShape`; a deletion effect with `cause_position` keeps decoding. `crates/application/tests/recovery_replay.rs` -- `recovery_evidence_import_*`: `chain_from_files` of such a segment is `Invalid` and nothing is written.
- [ ] Stage 1: `scripts/pilot-backup.sh` self-test -- scenarios that fail on the current script: `recovery-resolve` runs (without `--writers-stopped`) before the first `recovery-check` and before the export, also with `unproven=0`; exit 16 continues into the `unproven` rule (refused, or warned with the option); another non-zero exit aborts with "nothing was kept" before any check or export.
- [ ] Stage 2: `recovery_replay.rs`, `deletion_completion.rs`, `cli/src/deletion.rs` -- accept-segment lookup, `record_state` on the replay's evidence, `RecordState::NotAccepted`.
- [ ] Stage 2: `domain/src/recovery.rs` -- `shape_ok` rejects `cause_position` on outcome kinds.
- [ ] Stage 2: `scripts/pilot-backup.sh`, `docs/pilot-operations.md`, `deferred-work.md` -- the pre-backup resolve, the runbook steps, the 8.29 section.

**Acceptance Criteria:**
- Given A refused and B accepted for one material, when the record ends after A's refusal, then B is `record-not-durable` and a restore of the pre-request backup does not delete; once B's acceptance is in the record, the same record deletes on replay and the evidence position is the accept segment.
- Given a committed request whose outcome was lost and live `unproven=0`, when the backup runs, then `recovery-resolve` records the acceptance first and the exported record replays the deletion on an older backup; a request absent from the ledger is never recorded accepted or refused by the backup.
- Given tag 11 or 12 with a `cause_position`, when decoded or imported, then `BadShape` / import refused and the record is not extended.

## Implementation Notes

Stage 1 was written by a blocking child `omp -p` (read/edit/write/grep/glob, session id in `/tmp/b829/impl-sid`; output `/tmp/b829/stage1.out`). The orchestrator ran `cargo fmt --all` and the red run on the unchanged production code (`RUST_LOG=warn RUST_BACKTRACE=0`, logs `/tmp/b829/red-*.log`):
- `cargo test --no-fail-fast -p ideapot-application --test deletion_completion --test recovery_deletion --test recovery_replay recovery_evidence` exit 101: `deletion_completion` 0 passed / 3 failed (R3: the other request's refusal reports `Durable { sequence: 1 }`; an intent without its acceptance is `Durable`; the evidence sequence is the intent segment 1, not the accept segment 4), `recovery_deletion` 3 passed (these pin replay and `resolve_unproven`, unchanged by the fix: R4's library half is already correct, the defect is the runbook and the backup procedure), `recovery_replay` 0 passed / 1 failed (R5 import: the outcome with `cause_position` decodes).
- `cargo test -p ideapot-domain recovery_outcome` exit 101: 1 passed (a deletion effect keeps its `cause_position`), 1 failed (R5: tags 11 and 12 with `cause_position=Some(1)` decode).
- `scripts/pilot-backup.sh --self-test` exit 1 at `self-test: recovery gate step 130` (R4: the script never runs `recovery-resolve`).

Stage 1 contents, for the red run (expected failures on the unchanged code):
- `crates/application/tests/deletion_completion.rs`: `recovery_evidence_another_requests_refusal_is_not_durability`, `recovery_evidence_an_intent_without_its_acceptance_is_not_durable`, `recovery_evidence_the_accept_segment_is_the_evidence_position`, and the updated `the_recovery_record_must_hold_the_effect_and_the_ledger_must_reflect_it` (own record: sequence is the accept segment; another cause: not durable). Cases (a) and (b) assert "not `Durable`" plus the `RecordNotDurable` blocker instead of naming `RecordState::NotAccepted`, so the file compiles before Stage 2; Stage 2 tightens (b) to `NotAccepted` when the variant exists.
- `crates/application/tests/recovery_deletion.rs`: `recovery_evidence_another_requests_refusal_does_not_delete_until_this_one_is_accepted`, `recovery_evidence_a_lost_outcome_is_settled_by_resolve_before_an_older_backup_restores`, `recovery_evidence_a_request_absent_from_the_ledger_stays_unproven_without_writers_stopped`. These pin replay and `resolve_unproven`, which Stage 2 does not change: expected green on the unchanged code.
- `crates/domain/src/recovery.rs`: `recovery_outcome_with_a_cause_position_does_not_decode` (red), `recovery_outcome_a_deletion_effect_keeps_its_cause_position` (green).
- `crates/application/tests/recovery_replay.rs`: `recovery_evidence_import_refuses_an_outcome_that_carries_a_cause_position` (red).
- `scripts/pilot-backup.sh` self-test: a `recovery-resolve` case in the fake `docker` and steps 130-136 (red: the script never calls `recovery-resolve`).

Stage 2 written without a compiler or test run (the executing session has none; the orchestrator runs them). Changes: `VerifiedRecord::accepted_sequence` (`recovery_replay.rs`); `record_state` judges the request's own cause (`Original`/`Replayed` confirmation of the live request event) and its `RequestAccepted`, new `RecordState::NotAccepted` (CLI token `not-accepted`), only-other-requests is `NotInRecord`, a topic mismatch stays `NotReflected` (`deletion_completion.rs`, `cli/src/deletion.rs`); `RecoveryEffect::shape_ok` rejects `cause_position` on outcome kinds (`domain/src/recovery.rs`); `backup_recovery_step` runs `recovery-resolve` after the first (floor) `recovery-check` and before the check against the database and the export, then re-reads the plain check for the head; exit 0 and 16 continue, others abort (`scripts/pilot-backup.sh`); `docs/pilot-operations.md` (backup steps, `recovery-resolve` paragraph, self-test paragraph, `record-not-durable` row) and `deferred-work.md` (8.29 section, 8.8 claim corrected). Stage 1 test (b) now asserts `RecordState::NotAccepted`. Not run, so unverified: the Verification commands. The e2e specs `deletion-audit-flow.spec.ts` and `material-deletion.spec.ts` expect no `record-not-durable` after a request; the server writes the acceptance from a detached task, so a read before it lands now shows the reason for longer than before (not changed, not run).

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 29 findings (blind 14 rows from 11 bullets, edge 2, verification-gap 3, intent-alignment 10) — high 0, medium 4, low 17, false 8, maybe-false 0
- reviewer note: four lenses ran as blocking child `omp -p` processes (read/grep/glob only, no skills, rules or context files, no session), launched in one message with prompts from the step file; the diff (`git diff <baseline>`, 54.6 kB, the plan excluded) was `/tmp/b829/diff.patch`, outputs `/tmp/b829/rev-*.out`. The blind lens's finding 8 listed four gaps; each has its own row.
- findings:
  - `[low]` `[patch]` blind 1 (step 4 of the backup steps hard-coded `--writers-stopped` and then said to add it only when no commit is in flight): the command is now `recovery-resolve [--writers-stopped]` with the flag explicitly conditional and the line wrapped.
  - `[medium]` `[patch]` blind 2 (recovery-resolve ran before the `--expected-head` floor was applied, so a stale or forked record would be appended to before the check refused it): the backup now runs the plain `recovery-check` with the floor first, then `recovery-resolve`, then the plain check again; the head of the second check is the one the `--with-db` check and the export compare against. Self-test steps 137-140 pin the order, the post-resolve head and that a stale first check never reaches `recovery-resolve`.
  - `[low]` `[patch]` blind 3 ("nothing was kept" after an abort while the acceptance appended by resolve stays): the runbook backup paragraph and deferred-work caveat (d) say the abort message is about the backup set and the appended acceptance (a fact, idempotent) remains.
  - `[low]` `[patch]` blind 4 (exit 16 echoed the CLI's `FAIL unapplied` line on a continuing path): the step prints a neutral line without `FAIL`; step 133 asserts it.
  - `[low]` `[patch]` blind 5 (the unproven refusal message was garbled): rewritten as two options, keeping the substrings the self-test checks.
  - `[false]` `[reject]` blind 6 (`.all(..)` on an empty `confirmations` reports `NotInRecord`): the early return already requires a deletion position of the material, so at least one confirmation exists; a mixed `ByOtherRequest`/`TargetAbsent` set is `NotReflected` on purpose (an own-topic mismatch is not another request's evidence).
  - `[low]` `[patch]` blind 7 (the other-cause assertion weakened from `Durable` to `!Durable`): both assertions are now `assert_eq!(.., RecordState::NotInRecord)` plus the blocker.
  - `[medium]` `[patch]` blind 8a / verification-gap 1 (no test reaches the `Replayed` branch of `record_state`): `recovery_evidence_a_replayed_request_is_durable_on_its_causes_acceptance` (a ledger request with its own event id whose causation is the cause; full record is `Durable` at the accept segment and `complete()`; intent only is `NotAccepted`).
  - `[low]` `[reject]` blind 8b (no test for `NotReflected` when an acceptance exists but the ledger lacks the request): that state is the existing wrong-topic case (`TargetAbsent`); an accepted request the ledger lacks is the replay's job and is covered by the `recovery_deletion` tests.
  - `[low]` `[patch]` blind 8c / verification-gap 3 (nothing pins the CLI `record=` token of the new variant): `the_status_line_prints_the_exact_record_token_of_every_record_state`.
  - `[low]` `[reject]` blind 8d (no `record_state` test for a cause with both a refusal and an acceptance): `accepted_sequence` reads only `RequestAccepted` and ignores refusals; the replay's acceptance-wins rule is already pinned by `an_acceptance_wins_over_a_refusal_of_the_same_request_in_either_order`.
  - `[false]` `[reject]` blind 9 / edge 2 (a stored outcome with `cause_position` would no longer decode): the only constructors of outcome effects are `accepted_for` and `rejected_for`, which use `bare` with `cause_position: None`; `recovery_golden` already asserts it; the segment codec writes the field only through the effect. No earlier build can have stored such a record.
  - `[low]` `[patch]` blind 10 (`record=durable:<n>` changed meaning): stated in the runbook blocker table and deferred-work caveat (e).
  - `[low]` `[patch]` blind 11 (the 8.29 verification entry had no results; a stray blank line before 8.28): the entry carries the red and green runs and the blank line is gone.
  - `[medium]` `[patch]` edge 1 (same as blind 2): fixed with blind 2.
  - `[false]` `[reject]` edge 2 (same as blind 9).
  - `[medium]` `[patch]` verification-gap 1 (the `Replayed` branch is untested): fixed with blind 8a.
  - `[low]` `[patch]` verification-gap 2 (the `NotInRecord`/`NotReflected` split for other-request effects is not pinned): the assertions of blind 7 pin `NotInRecord` in both places; the `NotReflected` side is the unchanged wrong-topic test.
  - `[low]` `[patch]` verification-gap 3 (the CLI mapping of `NotAccepted` is unverified; the lens suggested `defer`): the one-line unit test was cheaper than a deferral, see blind 8c.
  - `[low]` `[reject]` intent 1 (R3 is tested on two fixtures, no single test links the replay result and the verdict): replay and verdict both read the same proof (a `RequestAccepted` for the request's cause); `recovery_deletion` pins the replay on the prefix and the full record, `deletion_completion` pins the verdict on the same record shapes. A joint test needs a second world with a pre-request backup next to the assessing world and adds no new behavior.
  - `[low]` `[patch]` intent 2 (the A-refusal state asserts only `!Durable`): the same fix as blind 7.
  - `[false]` `[reject]` intent 3 (the diff adds `RecordState::NotAccepted` and makes intent-only records not durable beyond the named scenarios): descriptive; the ticket's scenario 2 requires "B's own acceptance in the record" for durable, and an intent without an acceptance is exactly the state in which a pre-request backup refuses replay. The consequence for older records is documented (caveat a).
  - `[low]` `[reject]` intent 4 (the script's `recovery-resolve` call is verified by a fake `docker`, the lost-outcome behavior by library tests, nothing connects the two): the CLI `resolve` is a thin call to `resolve_unproven` (read), and `workbench_deletion_removal` runs the real CLI; a real-image run is 8.35's rehearsal and is recorded as residual risk.
  - `[low]` `[patch]` intent 5 (nothing asserts that the exception path writes no acceptance): self-test steps 133-135 (exit 16, with and without `--accept-unproven-deletions`) now assert no `--writers-stopped`; the library test `recovery_evidence_a_request_absent_from_the_ledger_stays_unproven_without_writers_stopped` asserts the record is unchanged.
  - `[false]` `[reject]` intent 6 (whether `recovery-resolve` needs other flags or environment than `recovery-check --with-db`): `resolve` and the with-db check both call `open_record()` and `Backend::open_undecorated()` in `crates/cli/src/recovery.rs`; the same container invocation applies.
  - `[false]` `[reject]` intent 7 (the import test is not in the ticket's command): it is in `recovery_replay`; run explicitly below (`recovery_evidence`, 1 passed).
  - `[low]` `[reject]` intent 8 (`chain_from_files` is not an actual append): the append path is `import_chain`, reachable only with an `Ok` chain; the refusal happens before any write, which is what the test asserts.
  - `[false]` `[reject]` intent 9 (no red-first evidence in the diff): the red run is recorded in Implementation Notes (exit 101 / 1 per command).
  - `[false]` `[reject]` intent 10 (no run output in the diff): the runs are recorded in Auto Run Result.

## Design Notes

Durable means "a restore of an older backup with this record deletes the material": `plan` applies a request the ledger lacks only for a cause with `RequestAccepted`. `record_state` therefore matches the request's own cause (`Original`: the live request event id; `Replayed`: the cause its causation names) and requires that cause's acceptance. A record written before outcomes existed (intent only) stays not durable until `recovery-resolve` appends the acceptance from the live ledger.

## Verification

**Commands:**
- `cargo test -p ideapot-application --test deletion_completion --test recovery_deletion --test recovery_replay recovery_evidence` -- expected: all pass (count recorded)
- `cargo test -p ideapot-domain recovery_outcome` -- expected: pass
- `scripts/pilot-backup.sh --self-test` -- expected: exit 0
- `cargo xtask verify` -- expected: exit 0

## Auto Run Result

**Summary.** The completion judgement and the restore replay now read one proof: a request is durable only when the recovery record holds the request's own deletion effect and its `RequestAccepted`, and the evidence position is the segment holding that acceptance. Every backup first settles committed-but-unrecorded acceptances against the live database (`recovery-resolve`, acceptance only), and tags 11/12 carrying a `cause_position` are refused at decode and import.

**Files changed.**
- `crates/application/src/recovery_replay.rs` -- `VerifiedRecord::accepted_sequence`.
- `crates/application/src/services/deletion_completion.rs` -- `record_state` on the request's own cause plus its acceptance; `RecordState::NotAccepted`; other-request-only records are `NotInRecord`.
- `crates/cli/src/deletion.rs` -- `record=not-accepted` token and a token test.
- `crates/domain/src/recovery.rs` -- `shape_ok` rejects `cause_position` on outcome kinds; `recovery_outcome_*` tests.
- `scripts/pilot-backup.sh` -- check, `recovery-resolve`, check again, then the existing with-db check and export; self-test steps 130-140.
- `docs/pilot-operations.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- runbook steps, blocker table, 8.29 section, the corrected 8.8 claim.
- Tests: `deletion_completion.rs` (4 `recovery_evidence_*`, 1 updated), `recovery_deletion.rs` (3), `recovery_replay.rs` (1).

**Findings (ticket R3, R4, R5).** R3 confirmed and fixed (the refusal of A made B durable; an intent without acceptance was durable; the evidence position was the intent segment). R4 confirmed as a runbook and backup-procedure defect: the library half (`count_unproven` on the live ports is 0, replay refuses `Unproven(1)`, `resolve_unproven` writes the acceptance, the same record then erases on the older backup) was already correct and its test passes before and after; the failing-first evidence is self-test step 130; the fix is the pre-backup resolve and the runbook. R5 confirmed and fixed.

**Review.** 29 finding rows: 16 patched (medium 4 rows in 2 entries: the floor-before-resolve order, `Replayed` coverage; low 12), 0 deferred, 13 rejected (8 false, 5 low), each with its reason in the triage log.

**Follow-up review recommended: true.** Two medium entries were patched in the first pass; the unverified risk is that the new backup order and the `record=not-accepted` window were exercised only against a fake `docker` and the memory backend, not against a real image and compose stack.

**Verification** (`RUST_LOG=warn RUST_BACKTRACE=0`, `CARGO_TARGET_DIR=/mnt/build/cargo-magicpot`, logs in `/tmp/b829/`):
- Red (production unchanged): `cargo test --no-fail-fast -p ideapot-application --test deletion_completion --test recovery_deletion --test recovery_replay recovery_evidence` exit 101 (3 failed / 3 passed / 1 failed); `cargo test -p ideapot-domain recovery_outcome` exit 101 (1 failed); `scripts/pilot-backup.sh --self-test` exit 1 (step 130).
- Green: the same `recovery_evidence` filter exit 0 (deletion_completion 4, recovery_deletion 3, recovery_replay 1 passed); `cargo test -p ideapot-domain recovery_outcome` exit 0 (2 passed); `scripts/pilot-backup.sh --self-test` exit 0; `cargo test -p ideapot-application --tests` exit 0; `cargo test -p ideapot-cli --test workbench_deletion_removal` exit 0 (6 passed); `cargo test -p ideapot-cli --bins exact_record_token` exit 0 (1 passed); `cargo clippy -p ideapot-application -p ideapot-domain -p ideapot-cli --all-targets -- -D warnings` exit 0; `cargo check --workspace --all-targets` exit 0; `cargo xtask verify` exit 0 (161 s, ALL GUARDS PASSED).
- Not run: the compose e2e specs and a real-image backup rehearsal.

**Residual risks.** (1) The server records outcomes from a detached task, so S-05 can show `record-not-durable` for a moment after a request until the acceptance lands (the CLI path writes it in the same commit); the e2e specs that assert its absence poll but were not run. (2) Records written before outcomes existed stay not durable until `recovery-resolve` appends the acceptance. (3) The backup's resolve appends to the live record before the backup can still abort; the append is a true fact and idempotent. (4) No real-image or compose run of the new backup order.
