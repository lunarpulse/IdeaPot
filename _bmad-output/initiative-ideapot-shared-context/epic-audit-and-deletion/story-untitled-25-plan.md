---
title: '8.25 접수를 입증할 수 있는 이미지로만 격리 복구본을 이관하고 재생한다'
type: 'bugfix'
ticket: '25'
created: '2026-12-18'
status: 'done'
baseline_revision: 'da52c8b163bd305c6e51f9056f5c97d3815507e6'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-22-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** `scripts/pilot-backup.sh restore` runs the selected image's `recovery-apply` (R1) before it knows whether that image understands acceptance proofs (8.14, tags 11/12). An 8.7–8.13 image reads a tag-10-only record (an interrupted first request) and, against a compatible dump taken before the request, applies it and erases the text although nothing was ever accepted. And a migration-0021 dump (R2) passes the compatibility check but is never migrated before replay, so the replay of a post-backup deletion (and even the read of reservations for a deletion already in the dump) hits the missing `attachment_reservation.target_material_id` (migration 0022) and fails; retrying repeats the failure.

**Approach:** After the restored database is within what the image supports and before any `recovery-apply`, the restore (1) proves with a read-only `recovery-check --expected-head` that the selected image reports acceptance proofs (its `ok` line carries the `unproven=` field that 8.14 added; absent means refuse), then (2) migrates the isolated restored database with the selected image (`app /app/cli migrate`) under the incomplete-restore marker and re-reads `db-state` to confirm the migration level, and only then replays. Any failure keeps the marker, never calls `recovery-apply` after a failed proof or migration, and starts no service.

## Boundaries & Constraints

**Always:** The marker stays on every failure after the first mutation; the production database is never touched (restore only goes into a fresh isolated project); `recovery-apply` is called zero times when the capability check or the migration fails; the capability check is read-only and needs no database; behavior outside restore (backup, verify, prune, release script, CLI, application code) does not change.

**Never:** No new CLI subcommand, flag or output field (the existing `unproven=` field is the capability signal); no weakening of the existing compatibility refusal; no rerun of migration for an already-current database beyond what `migrate` does (it is idempotent); do not edit `.env`.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Proof-aware image, current dump | check prints `unproven=na`; migrate and db-state succeed (level = target) | order: [import] → check → migrate → db-state → apply → check --require-applied; marker cleared by the caller | none |
| R1: image predates acceptance proofs | check ok line without `unproven=` (tag-10-only record, dump before the request) | exit 1, "INCOMPLETE", marker stays, no migrate and no `recovery-apply` in the call log, restored text untouched | `restore_recovery_fail` path |
| R1: check fails | check exits non-zero or prints garbage | same refusal naming the class; `recovery-apply` never called | `restore_recovery_fail` |
| R2: 0021 dump, supported image | migrate succeeds, db-state reports the image's embedded max | replay sees the 0022 schema; the deletion accepted after the dump and the one already in the dump are both replayed and verified | none |
| R2: migration fails | `migrate` exits non-zero | exit 1, marker stays, no `recovery-apply`, no service started, production DB unchanged | `restore_fail` |
| R2: level after migration is not the image's | db-state max ≠ target migrations (or unreadable) | exit 1, marker stays, no replay | `restore_fail` |

</intent-contract>

## Code Map

- `scripts/pilot-backup.sh` -- `cmd_restore` (line ~560-640) invalidates sessions then calls `restore_recovery_gate "$dir" "$expected_head" "$import"`; `restore_recovery_gate` (~line 650) = import → apply → `recovery-check --with-db --require-applied`; `restore_recovery_fail <step> [detail]` prints class+hint from `RC_EXIT`/`RC_OUT`, keeps the marker, exits 1; `restore_fail <msg>` same for non-recovery failures; `live_db_state <image>` runs `app /app/cli db-state`; `recovery_cli` runs a CLI command in a one-off `app` container; `pcompose "$CTX_IMAGE" "$CTX_CONFIG" run --rm --no-deps -T app /app/cli migrate` is the documented migration step (docs/pilot-operations.md, promote step 4).
- `scripts/pilot-backup.sh` `gate_selftest` (~line 776-) -- fake `docker` shell function + `gate_scenario <import> [VAR=value...]` (calls `restore_recovery_gate` with the marker begun, sets `out`, `rc`, `log`). Existing steps 41-52 assert call order and "no recovery-check after a failed apply"; they must be updated where the new probe call changes them (e.g. compare against the `--require-applied` call, not the first `recovery-check`). The fake's plain `recovery-check` branch is shared with the backup scenarios and prints `unproven=na`.
- `scripts/lib/pilot-guard.sh` -- `recovery_ok_line`, `recovery_field` (non-zero when the key is absent), `json_int`, `last_line`, `recovery_exit_class`: reuse.
- `crates/cli/src/recovery.rs:280-326` (`check`) -- prints `pending=… unproven=…` (`na` without `--with-db`); 8.7–8.13 builds (`git show 584f710^:crates/cli/src/recovery.rs`) print no `unproven=`. Read only; not changed.
- `crates/adapters/tests/pg_recovery_replay.rs` -- PostgreSQL scenario tests (`Pg::fresh_with_eraser` builds a migrated throwaway DB); add the `restore_migration` test here. `ideapot_application::testkit::recovery_replay_scenario` exports `Script`, `dump`, `Replayer`, `material_refs`, `SHARED_MATERIAL`, `WITHDRAWN_MATERIAL`, `OWNER`, `scenario_principals`; the replay/erase API is `ideapot_application::{recovery_replay, recovery_erasure}` (see `recovery_deletion_scenario` in `crates/application/src/testkit/recovery_replay_scenario.rs:669` for the call pattern). `ideapot_adapters::pg::migrate::migrate(&pool)` is the migration entry. `migrations/0022_reservation_target.sql` adds `attachment_reservation.target_material_id` (+ index `attachment_reservation_target_idx`) and is the last migration.
- `docs/pilot-operations.md` -- Restore steps (~lines 370-420, "Restore") and the Recovery record section (~line 600-660) describe the order of a restore and the replay; `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- add the 8.25 section (follow the 8.22–8.24 sections' form).
- Do not change: `crates/cli`, `crates/application`, `crates/adapters/src`, `scripts/pilot-release.sh`, `scripts/verify-pilot-backup.sh`.

## Tasks & Acceptance

Stage rule: do **Stage 1 only** until `## Implementation Notes` records the red run (the orchestrator runs every compiler and test and writes it). Stage 2 is done on the follow-up message.

**Execution:**
- [ ] Stage 1: `scripts/pilot-backup.sh` -- in `gate_selftest` call `restore_recovery_gate "$dir/gate/bk" "$head" "$import" diag-image 22` (five arguments) from `gate_scenario`, extend the fake `docker` with `recovery-check` probe branch (calls that carry `--expected-head` but neither `--with-db` nor `--require-applied`: output `${FAKE_PROBE_OUT-recovery-check: ok head=$fake_head segments=3 effects=2 pending=na unproven=na}`, exit `${FAKE_PROBE_RC:-0}`; keep every other branch as is), a `/app/cli migrate` branch (exit `${FAKE_MIGRATE_RC:-0}`, optional `${FAKE_MIGRATE_OUT-}`), and a `/app/cli db-state` branch printing `{"backend":"pg","migrations_applied_max":${FAKE_APPLIED_AFTER:-22},"migrations_applied_count":22,"ledger_event_schema_max":2}`. Add scenarios (new numbers 101 and up, never renumber): R1 old-format probe line (no `unproven=`) -> rc 1, "INCOMPLETE" and "unproven" in the output, marker present, log has no `recovery-apply` and no `migrate`; probe exit non-zero and probe garbage -> same refusal; R1 with import: the import still comes first and apply is still never called; R2 happy path order import? -> check -> migrate -> db-state -> apply -> final check (line numbers strictly increasing); migrate failure -> rc 1, marker, no `recovery-apply`, no final check; db-state level different from 22 after migrate -> rc 1, marker, no `recovery-apply`. Update existing steps 41-52 only as far as the extra probe/migrate/db-state calls require.
- [ ] Stage 1: `crates/adapters/tests/pg_recovery_replay.rs` -- add test `restore_migration_replays_a_0021_dump_after_migrating_it_holds_on_postgres` (`#[tokio::test] #[ignore = "requires PostgreSQL 18.6 via DATABASE_URL or Docker"]`, same Pg start/finish/spawn pattern as its neighbours). History: one record; a "full" database runs stage A, `request_deletion(SHARED_MATERIAL)`, `request_deletion(WITHDRAWN_MATERIAL)` through `RecordingCommitPort`; a second "dump" database runs stage A and `request_deletion(SHARED_MATERIAL)` (a separate throwaway record), then is regressed to a 0021 dump: drop index `attachment_reservation_target_idx`, drop column `target_material_id`, delete the `_sqlx_migrations` row of version 22. Assert on the 0021 database that the replay (`replay`) fails (the missing column) and leaves the ledger event count unchanged and both texts present; then `migrate(&pool)`; then the replay applies the post-dump deletion and skips the one already in the dump (`ReplayReport { applied: 1, skipped: 1, noop: 0 }`), `erase_restored` confirms both materials, both texts are gone from the content store, `_sqlx_migrations` holds version 22 again, and the record is not appended to. Refactor `Pg::fresh_with_eraser` to expose the pool for this test without changing the other tests.
- [ ] Stage 2: `scripts/pilot-backup.sh` -- `restore_recovery_gate <backup-dir> <expected-head> <import> <diag-image> <target-migrations>`: after the optional import and before anything else run the read-only probe `recovery-check --expected-head "$head"`; accept only an `ok` line that carries an `unproven=` field (value `na` or digits); otherwise `restore_recovery_fail` with a message that names that the selected image does not report acceptance proofs (`unproven`; images built before 8.14 treat an unaccepted request as accepted) and to restore with a current image; keep the marker; never reach migrate or apply. Then `restore_migrate`: `pcompose "$CTX_IMAGE" "$CTX_CONFIG" run --rm --no-deps -T app /app/cli migrate`, failure -> `restore_fail` (database may be partly migrated, drop and redo); then `live_db_state "$diag"`, `json_int … migrations_applied_max` must equal `<target-migrations>`, else `restore_fail`; print `restore: migrated the restored database to migration N with the target image`. Then the existing apply and final check. Update the call in `cmd_restore` (pass `"$diag" "$target_migrations"`) and the comments of the gate and of the file header.
- [ ] Stage 2: `docs/pilot-operations.md` -- restore procedure and Recovery record text: the order is now import (optional) → acceptance-proof capability check → migrate the restored database with the target image → replay → final check; an image that does not report `unproven` is refused with the marker kept; a failed migration keeps the marker and nothing replays. `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 8.25 section (what changed, what is verified, what remains: e.g. the compose e2e `verify-pilot-backup.sh` was not rerun if so).

**Acceptance Criteria:**
- Given a record with only an unaccepted tag-10 request and a dump taken before it, when the restore is run with an image whose `recovery-check` line carries no `unproven=`, then `recovery-apply` is never called, the restore exits 1 with the marker kept, and the restored text is untouched.
- Given a migration-0021 dump and a supported image, when the restore runs, then the restored database is migrated under the marker, the migration level is read back and equals the image's, and only then the record is replayed: the deletion accepted after the dump and the one already in the dump are both replayed and verified, and the marker is cleared only after the final check.
- Given the migration fails or its level cannot be confirmed, when the restore runs, then it exits 1 with the marker kept, without replay and without any service started.
- `scripts/pilot-backup.sh --self-test` and `cargo test -p ideapot-adapters --features pg --test pg_recovery_replay restore_migration -- --include-ignored` pass; the new self-test scenarios and the Rust test fail on the pre-change code.

## Implementation Notes

**Stage 1 red run (orchestrator, `RUST_LOG=warn`, pre-fix `restore_recovery_gate`, logs `/tmp/b825/red-*.log`):**
- `scripts/pilot-backup.sh --self-test` exit 1: `self-test: recovery gate step 101` (the happy path expects the probe, migrate and db-state calls the unfixed gate never makes). Findings R1 and R2 each reproduce through the self-test scenarios 101-121 against the current gate (it calls `recovery-apply` directly, never probes the image and never migrates).
- `cargo test -p ideapot-adapters --features pg --test pg_recovery_replay restore_migration -- --include-ignored` exit 101: the Stage 1 test does not compile (`tokio::spawn(async move { restore_migration_scenario(&suite).await })` -- "implementation of `Send` is not general enough" for `&Script`/`&Pool`; the scenario is an `async fn(&Pg)`). Stage 2 also repairs this: make the scenario take the owned `Arc<Pg>` (a `fn` returning `impl Future<Output = ()> + Send + 'static` built from `async move`), keep the spawn pattern of the neighbours.

**Stage 2 and patches (green):** `restore_recovery_gate` now takes `<dir> <head> <import> <diag> <target-migrations>`: import, the read-only `recovery-check --expected-head` probe (`unproven=` value `na`/digits required, else `restore_recovery_fail` with the marker kept), `restore_migrate` (`app /app/cli migrate`, then `db-state` through the diagnostic image must report `migrations_applied_max` equal to the target, else `restore_fail`), then the unchanged apply and final check; `cmd_restore` passes `"$diag" "$target_migrations"`. The owned `Arc<Pg>` alone did not make `tokio::spawn(restore_migration_scenario(..))` compile (`Send` not general enough); the test runs the scenario as a `LocalSet` local task instead. Review patches: `first_line` returns 999999 for an absent call and steps 103/104 assert presence; self-test steps 122/123 (db-state failing read); the PG test counts the `target_material_id` column (0 → 1), matches `ReplayError::Database` and runs a second replay; docs wording and wrapping.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 17 rows from 27 raw lens findings (rows group findings with one root cause; a grouped row keeps every member's id) — high 0, medium 1, low 15, false 1, maybe-false 0
- reviewer note: four lenses ran as blocking child `omp -p` processes (read/grep/glob only, context-free; logs `/tmp/b825/rev-*.out`), launched in one message; the diff file `/tmp/b825/diff.patch` held the tracked diff plus the plan.
- findings:
  - `[low]` `[reject]` blind 1: the PG test calls `migrate()` itself and so does not exercise the script — true and by design: the script's order and failure handling are pinned by the fake-docker self-test (101-123), the PG test pins what the script relies on (a 0021 schema makes the replay fail with a database error and `migrate` then makes the same replay succeed). No test joins the two, see the e2e row below.
  - `[low]` `[patch]` blind 2: the deferred-work 8.25 entry points at evidence not yet in the plan — the Auto Run Result is filled at finalization; the 검증 상태 bullet was rewritten to the final results.
  - `[low]` `[patch]` blind 3: the deferred-work text says the `Send` fix was an owned `Arc<Pg>`, the test uses `LocalSet` — the owned `Arc` did not compile (observed), the orchestrator switched to a local task; the entry and notes now say so.
  - `[low]` `[reject]` blind 4: `resume_unwind(into_panic())` panics on a cancelled join — the same line is in every neighbouring test; nothing cancels the task.
  - `[low]` `[patch]` blind 5: no second replay, no proof the schema is really 0021 — the test now counts the `target_material_id` column (0 before, 1 after) and runs a second replay (`applied 0, skipped 2`, ledger and record unchanged).
  - `[low]` `[patch]` blind 6: the `db-state` read-back has no failing-read scenario — added self-test steps 122 (db-state exits 1) and 123 (garbage output); both stop the restore with the marker kept and no apply.
  - `[low]` `[patch]` blind 7: docs call the level "the image's own" though a legacy image is operator-asserted — docs now say "the target's `migrations_embedded_max` (the image's own number; for a legacy image the operator's assertion)".
  - `[low]` `[reject]` blind 8 / edge 2: the probe runs after `recovery-import`, so a refused image leaves an imported record — the probe needs an initialised record (exit 11 on an empty store), so it cannot run first; every failure message already says "drop the database AND empty the bucket, then restore again (omit --import-record when the store already holds the record)", which is the right retry for an imported record. Docs for the record store emptying after a refusal are unchanged (existing text).
  - `[false]` `[reject]` blind 9a / edge 5 / vgap other 2 / intent (E): `unproven=` presence proves nothing about behavior — it was added by 584f710 together with the acceptance-proof replay refusal (same commit, `crates/cli/src/recovery.rs` and `recovery_replay.rs`), so no build prints it without having the behavior; the finding's image "prints the field but mishandles tag-10" cannot exist. The deferred-work note states the limit (field presence only).
  - `[low]` `[reject]` blind 9b / edge 3: the `0)` hint and the "built before 8.14" wording also show for garbage — the failing line names the actual output and the hint reads conditionally ("an image built before ... is not accepted"); a misleading cause for malformed output is cosmetic and the fix is another branch.
  - `[low]` `[patch]` blind 10: two doc lines over the file's wrapping — rewrapped, the migration warning now names emptying the bucket too.
  - `[low]` `[patch]` edge 1: `first_line` returns nothing for an absent call, so an order check with `-lt` could pass — it now returns 999999 and steps 103/104 assert the presence of the import, apply and `--require-applied` calls and their counts.
  - `[low]` `[reject]` edge 4 / vgap other 1: the fake's probe branch also catches a floor-bearing backup's plain check, which would ignore `FAKE_CHECK_*` — no scenario sets `FAKE_CHECK_*` with a floor recorded (step 73 uses defaults); routing by caller would need a second fixture variable for a case that does not exist.
  - `[low]` `[patch]` edge 6 / vgap 2: the pre-migration failure asserted only `is_err()` — it now matches `Err(ReplayError::Database(_))` and the column count proves the schema (the database error text is not carried by `PortError`, so a column-name match is not possible).
  - `[medium]` `[patch]` vgap 1 / intent (A, evidence): the real `restore` seam (`cmd_restore` argument order, `app /app/cli migrate` against the real image and compose service) is exercised only by the fake — action: ran the compose e2e `scripts/verify-pilot-backup.sh` against a run-owned stack (result in Auto Run Result); an older-level (0021) dump through the real script is not built by that rehearsal, which stays recorded in deferred-work.
  - `[low]` `[reject]` intent (3, failing-first): the R1 red run is step 101 (happy path), not an R1 case; R2's red run is a compile error — step 101 was the first failure of a self-test that stops at the first failing step, so R1/R2 refusal steps 106-123 were never separately observed red; the R2 PG assertions "replay fails before migrate, passes after" pass on the pre-change code by construction (they test the adapter, the finding is the script). Recorded here instead of being papered over: the script change is covered by the red step 101 (the unfixed gate never probes, migrates or reads db-state, which 101-105 and 116-123 all need).
  - `[low]` `[reject]` intent (verification status / no refutation evidence): plan Auto Run Result was empty during review (filled at finalization); no finding was refuted, so no refutation artifacts apply.

## Auto Run Result

- **Status:** done, route full (two blocking child `omp -p` implementers, read/edit/write only), review thorough (four blocking child `omp -p` lenses, read-only).
- **Summary:** `scripts/pilot-backup.sh restore` now (after the optional import and before any `recovery-apply`) proves with the read-only, database-free `recovery-check --expected-head` that the selected image reports acceptance proofs (`unproven=`), refusing an older image with the marker kept (R1); then migrates the isolated restored database with the selected image (`app /app/cli migrate`) and reads `db-state` back, which must equal the image's migration level, before replaying (R2). A failed proof, migration or read-back keeps the marker, calls `recovery-apply` zero times and starts no service.
- **Files changed:** `scripts/pilot-backup.sh` (gate, `restore_migrate`, fake-docker self-test steps 101-123, hint for exit 0); `crates/adapters/tests/pg_recovery_replay.rs` (`restore_migration_replays_a_0021_dump_after_migrating_it_holds_on_postgres`, `fresh_with_pool`); `docs/pilot-operations.md` (restore procedure and marker/replay paragraphs); `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (8.25 section); this plan.
- **Per finding:** R1 confirmed and fixed (the unfixed gate called `recovery-apply` on an image that prints no `unproven=`); R2 confirmed and fixed (a replay on a 0021-shaped database fails with a database error until `migrate` runs, and the unfixed restore never ran it).
- **Review breakdown:** 27 raw findings in 17 rows — patches applied 9 rows (low 8, medium 1), rejected 8 rows (low 7, false 1) with reasons in the log, deferred 0; follow-up review recommended: false (no `high`, one `medium` patched).
- **Verification (`RUST_LOG=warn`, logs under `/tmp/b825`):** red run before the fix: `scripts/pilot-backup.sh --self-test` exit 1 (`recovery gate step 101`), PG test exit 101 (did not compile). Green: `scripts/pilot-backup.sh --self-test` exit 0; `cargo test -p ideapot-adapters --features pg --test pg_recovery_replay restore_migration -- --include-ignored` exit 0 (1 test); `cargo fmt --all -- --check` exit 0; `cargo clippy -p ideapot-adapters --features pg --tests -- -D warnings` exit 0; `cargo xtask verify` exit 0 (ALL GUARDS PASSED, run before and after the review patches, 2m28s and 2m44s); `tickets.py status epic-audit-and-deletion` printed `"problems": null`. Compose e2e `scripts/verify-pilot-backup.sh /home/lunarpulse/dev_ws/IdeaPot /tmp/b825/evidence`: exit 1 at `p1-up` (the images built in 844 s) because the compose file requires `TRACER_SCOPE_ADMIN_PASSWORD` (8.3, 5eaf8cf) and that script's `stack.env` lacks it; unrelated to this change, no restore ran; its leftovers (three projects, run image tags) were removed by the script's cleanup and one tag from an earlier interrupted attempt by hand.
- **Residual risks:** the real script-to-image seam (`cmd_restore` argument order, `app /app/cli migrate` through compose) and a 0021 dump restored through the real script are exercised only by the fake-docker self-test and the in-process PG test, because the compose rehearsal is broken for an older reason (recorded in deferred-work); the capability signal is the presence of the `unproven=` value, which 584f710 introduced together with the acceptance-proof replay, so it is exact for builds from this repository's history.

## Design Notes

The capability signal is the existing `unproven=` field of `recovery-check` rather than a new field in `db-state --embedded`: a new field would be missing from every proof-aware image built between 8.14 and now and would refuse images that can prove, while the `unproven=` field is the actual 8.14 behavior. The probe is the database-free `recovery-check --expected-head` (`unproven=na`), so it works on an unmigrated 0021 dump and runs before the migration; a build before 8.14 prints no such field.

## Verification

**Commands (A8; `RUST_LOG=warn`; logs under a run-owned `/tmp/b825`):**
- `scripts/pilot-backup.sh --self-test` -- exit 0 (fails with the new steps before Stage 2)
- `cargo test -p ideapot-adapters --features pg --test pg_recovery_replay restore_migration -- --include-ignored` -- exit 0
- `cargo fmt --all -- --check`, `cargo clippy -p ideapot-adapters --features pg --tests -- -D warnings` -- exit 0
- `cargo xtask verify` -- exit 0
- `uv run _bmad/method/scripts/tickets.py --project-root . status epic-audit-and-deletion` -- `problems` empty
