---
title: '8.15 접수 여부가 입증되지 않은 삭제 요청이 있으면 백업을 거부한다'
type: 'feature'
ticket: '15'
created: '2026-12-18'
status: 'done'
baseline_revision: '8b94ce1be77b9d6da678016930a05c31f0523752'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-14-plan.md'
warnings: []
deferred:
  - summary: >-
      `recording_commit` (the CLI's env-built, inline factory) is not itself called by any test; the factory test pins `recording_commit_inline_over` and `recording_commit_over`, and `recording_commit` is one line over the first.
    evidence: |-
      Verification-gap lens: changing `recording_commit` to the detached factory leaves both new tests green. The CLI side stays observed end to end by `e2e/deletion-audit-flow.spec.ts` (a CLI deletion request must leave `unproven=0`), which a detached outcome task lost at process exit would break. A direct test needs the `IDEAPOT_RECOVERY_S3_*` environment pointing at an S3 stub that can hold a PUT.
    location: >-
      crates/adapters/src/recovery_s3.rs:recording_commit
    severity: low
  - summary: >-
      `scripts/pilot-backup.sh --self-test` is not run by `cargo xtask verify` or CI, so the new refusal logic is checked only when someone runs it by hand.
    evidence: |-
      Verification-gap lens: no reference in `xtask/src/main.rs` or `.github`; pre-existing for every self-test of this script, not introduced by this change.
    location: >-
      xtask/src/main.rs
    severity: low
---

<intent-contract>

## Intent

**Problem:** `scripts/pilot-backup.sh backup` checks the recovery record without the database, so a deletion request whose acceptance is unproven (8.14: effect without `RequestAccepted`/`RequestRejected`, absent from the ledger) is dumped into a backup that can then only be restored after `recovery-resolve`; the refusal shows only at restore time. Two 8.14 test gaps also remain: no test drives the CLI binary with a nonzero `unproven` count, and no deterministic test tells `recording_commit` (outcome written inline) from `recording_commit_over` (outcome written by a detached task).

**Approach:** The backup runs `recovery-check --with-db` against the live database before anything is dumped and refuses (exit 1, nothing kept) when `unproven` is above 0; the runbook says to run `recovery-resolve` first and names the explicit, one-off operator option that lifts the refusal. The two test gaps get tests: the CLI binary against a hand-made record in an object store, and the two commit-hook factories over a record port whose outcome write can be held.

## Boundaries & Constraints

**Always:**

- The refusal comes after the existing no-database `recovery-check` and BEFORE `recovery-export`, the dump and the object copy. A refusal leaves nothing in the backup root (the temp directory is cleaned as for every other failure) and names `recovery-resolve`, the count and the override option.
- The override is the explicit backup option `--accept-unproven-deletions`. It lifts ONLY a normally read `unproven>0`: the with-db check exited 0, printed a `recovery-check: ok` line with a valid head equal to the first check's head and numeric `unproven`. A failing check (any nonzero exit: corrupt, unreachable, stale, unapplied), a malformed or non-numeric line (`unproven=na`), a head that differs from the first check's, or a damaged record is refused even with the option. The option never bypasses the recovery gate, the floor check or the export. With the option and `unproven>0` the backup prints a warning that names the count and that a restore of this set refuses until `recovery-resolve` settles it.
- `unproven=0` (the clean record) passes with or without the option, exit 0, and the option then prints nothing extra.
- The with-db check passes the release record's floor as `--expected-head` exactly as the first check does.
- The CLI binary test needs no Docker, PostgreSQL or network beyond loopback: Turso dev backend file, a loopback S3 stub the test starts in-process, the record written through `S3RecoveryRecord`. It asserts the exit code AND the output line of each command.
- The factory test distinguishes the two factories without a sleep, a timeout race or a wall-clock threshold: a record port whose second append (the outcome) blocks until the test releases it, and the test observes pending versus ready.

**Never:** change the CLI's `recovery-*` commands, exit codes or ok-line fields; change `recovery_commit`, replay, resolve or the record codec; make the override a default, an environment variable or part of the manifest; skip the refusal when the with-db check cannot be read; add product code only to be testable beyond the one inline factory named below; weaken a 8.14 assertion.

</intent-contract>

## Code Map

Baseline: HEAD at plan creation. Mechanisms: `story-untitled-14-plan.md`.

- `scripts/pilot-backup.sh` -- `backup_recovery_step <tmp>` (line ~264) runs `recovery_cli ... recovery-check [--expected-head floor]`, parses `head`, then exports. Add the with-db check between them. `cmd_backup` parses options (`--kind`, `--pull`); add `--accept-unproven-deletions` (global `ACCEPT_UNPROVEN=0|1`, like `PULL_POLICY`). Helpers in `scripts/lib/pilot-guard.sh`: `recovery_ok_line`, `recovery_field`, `valid_head`, `recovery_exit_class`, `last_line`. `die`/`refuse` print and exit 1. Header comment, `usage()`, the `usage:` block at the top and `restore_recovery_gate` neighbours must list the option. `gate_selftest` holds the scripted fake `docker` (`FAKE_*` variables, scenarios `backup_scenario`/`gate_scenario`, step numbers returned): the fake's `recovery-check` answers every call; default output must carry `pending=0 unproven=0` for a `--with-db` call and `pending=na unproven=na` for one without it. Existing assertion `[[ $log != *"--with-db"* ... ]]` (step 63) becomes: the with-db check comes second, after the plain check and before `recovery-export`. A with-db call without `--require-applied` reads `FAKE_PREFLIGHT_OUT`/`FAKE_PREFLIGHT_RC`; the plain call and the restore gate's `--require-applied` call keep `FAKE_CHECK_OUT`/`FAKE_CHECK_RC`. `valid_head` heads in scenarios: `$head`, `$other`.
- `docs/pilot-operations.md` -- `## Backups` (the backup procedure and what refuses a backup) and `## Recovery record` (the 8.14 text around `recovery-resolve`, "unproven"): operator steps before a backup (`scripts/pilot-release.sh` stops writers; run `recovery-check --with-db`; if `unproven>0` run `recovery-resolve` against the live database, with `--writers-stopped` only when no commit is in flight, then back up), the exit-1 refusal text, `--accept-unproven-deletions` (one backup only, what it does and does not lift, the consequence at restore, never for a failing check), and the `--self-test` coverage.
- `crates/adapters/src/recovery_s3.rs` -- `recording_commit` (env, inline) and `recording_commit_over` (given record, detached) both go through private `gated_recording_commit(commit, record, detached_outcomes)`. Add `pub async fn recording_commit_inline_over(commit, record)` (given record, inline) and make `recording_commit` call it after `record_from_env`. Update doc comments. Nothing else changes.
- `crates/adapters/tests/recording_commit_factories.rs` (new) + `[[test]]` entry with `required-features = ["s3"]` in `crates/adapters/Cargo.toml` -- uses `ideapot_application::testkit::{commit_memory::MemoryCommitPort, recovery_memory::MemoryRecoveryRecord}`; copy the `deletion_batch` shape of `crates/application/tests/recovery_commit.rs` (a `MaterialDeletionRequested` batch with an `Fixture` idempotency record). A wrapper `RecoveryRecordPort` delegating to `MemoryRecoveryRecord` gates the second `append` (the outcome; the first carries the deletion effect): it signals `entered` (a `tokio::sync::Notify`) and waits for `release`. Cases: `recording_commit_inline_over` -- the commit future stays pending while the outcome append is held, completes after release, and the record then holds `RequestAccepted`; `recording_commit_over` -- the commit future is ready while the outcome append is held, the record has no outcome yet, and after `release` plus the detached task finishing (poll the record until the outcome appears via `entered`/a completion `Notify` the wrapper signals after delegating, never a sleep) it holds `RequestAccepted`. Adapters must not depend on `ideapot-domain` (Guard A): use `ideapot_application` re-exports.
- `crates/cli/tests/recovery_unproven.rs` (new) -- modelled on `crates/cli/tests/checkpoint.rs` (sandbox temp dir, `Command::new(env!("CARGO_BIN_EXE_ideapot-cli"))`, `env_clear`, Turso dev ledger via `ideapot_adapters::turso::{open_dev_database, migrate, TursoCommit}`, env `IDEAPOT_BACKEND=turso`, `IDEAPOT_TURSO_DB_PATH`, `CURSOR_KEY` 64 hex). Loopback S3 stub: a `std::net::TcpListener` thread answering the path-style requests of `object_store` as `S3RecoveryRecord` makes them (`PUT /<bucket>/<key>` with `If-None-Match: *` -> 412 when the key exists, 200 + `ETag` otherwise; `GET /<bucket>/<key>` -> bytes with `Content-Length`, `ETag`, `Last-Modified`, 404 `NoSuchKey` XML; `GET /<bucket>?list-type=2&prefix=..&delimiter=/` -> `ListBucketResult` XML), unsigned. Env for the CLI: `IDEAPOT_RECOVERY_S3_ENDPOINT=http://127.0.0.1:<port>`, `..._BUCKET`, `..._ACCESS_KEY_ID`, `..._SECRET_ACCESS_KEY`, `..._ALLOW_HTTP=true`, `..._PREFIX`. The test makes the record with `S3RecoveryRecord::connect` + `init` + `append` of one `MaterialDeletionRequested` effect (no outcome), registers that material (`MaterialRegistered`, topic id matching the effect's) in the Turso ledger so the effect is `Unproven` (not `TargetAbsent`). Sequence and assertions (exit code and the `recovery-<cmd>: ok ...`/`FAIL <class>:` line): `recovery-check --with-db` -> 0, `pending=1 unproven=1`; `--require-applied` -> 16 `unapplied`, detail names 1 unproven; `recovery-apply --expected-head <head>` -> 17 `replay-failed` naming 1 request and `recovery-resolve`, and the ledger event count and the stored material text unchanged; `recovery-resolve` (no flag) -> 16 `unresolved=1`; `recovery-resolve --writers-stopped` -> 0 `accepted=0 rejected=1 unresolved=0`; then `recovery-check --with-db --require-applied` -> 0 with `pending=0 unproven=0` and `recovery-apply` -> 0 with the request not written (rejected = noop). A second case: no deletion effect in the record -> `recovery-check --with-db` is `pending=0 unproven=0`.
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- section `## 8.14 ...`: mark the two items this ticket closes as resolved (8.15) the way earlier builds did; add a `## 8.15` section with the resolution record and what remains (the override is an operator decision; the stub is not a real S3).
- Do not touch: `crates/cli/src/recovery.rs` behaviour, `crates/application`, `crates/domain`, `scripts/pilot-release.sh`, `scripts/verify-pilot-backup.sh` (a live-stack backup has `unproven=0`; its assertions on the new check output are not required).

## Tasks & Acceptance

**Implementation agents edit files only (CONVENTIONS `Delegated edits`): no cargo, compiler, formatter or test runs. No one-off scripts that edit files.**

**Execution:**
- [x] `scripts/pilot-backup.sh` -- with-db check, refusal, option, header/usage, self-test scenarios (clean 0, unproven refused exit 1 before export, option lifts only a numeric `unproven>0`, option does not lift exit 12/15/16, `unproven=na`, a changed head, a malformed line; the clean record passes with the option)
- [x] `docs/pilot-operations.md` -- runbook
- [x] `crates/adapters/src/recovery_s3.rs`, `crates/adapters/Cargo.toml`, `crates/adapters/tests/recording_commit_factories.rs` -- inline factory over a record, the deterministic factory test
- [x] `crates/cli/tests/recovery_unproven.rs` -- binary test with the S3 stub
- [x] `deferred-work.md` -- resolution lines

**Acceptance Criteria:**

- **AC1 (refuse):** Given a recovery record whose `recovery-check --with-db` reports `unproven>0`, when `pilot-backup.sh backup` runs, then it exits 1 naming `recovery-resolve`, the count and `--accept-unproven-deletions`, before `recovery-export`, the dump or the object copy, and keeps nothing. The shell self-test shows exit nonzero for that record and zero for a clean one.
- **AC2 (explicit override):** Given `unproven>0` read normally, when the same backup runs with `--accept-unproven-deletions`, then it continues with a warning naming the count; given any failing or malformed check, then it is refused even with the option.
- **AC3 (runbook):** the Backups section tells the operator to run `recovery-resolve` before the backup, how and when to use the option, and what a restore of such a set does.
- **AC4 (CLI binary):** Given a record in an object store holding one unproven deletion request, when the CLI binary runs `recovery-check --with-db`, `--require-applied`, `recovery-apply` and `recovery-resolve`, then the exit codes are 0, 16, 17 (nothing written, nothing erased), 16 (unresolved) and, with `--writers-stopped`, 0 with `unresolved=0`, after which the check shows `unproven=0`.
- **AC5 (factories):** Given a record whose outcome write is held, when a deletion request commits, then `recording_commit_inline_over`'s commit stays pending until the write is released and `recording_commit_over`'s commit is ready while the write is still held; both end with `RequestAccepted` in the record.

## Implementation Notes

Edit-only agent (`omp -p`, blocking) for the first implementation; nothing it wrote was compiled by it. Decisions and facts:

- `backup_recovery_step` runs the with-db check with the same `--expected-head` floor, requires exit 0, a `recovery-check: ok` line, a valid head equal to the first check's and a numeric `unproven` (`^[0-9]{1,15}$`, read base 10); then refuses on `unproven>0` unless `ACCEPT_UNPROVEN=1` (warning on stderr). Everything else dies with "nothing was kept".
- The self-test fake `docker` has three `recovery-check` answers (plain, `--with-db` for the backup via `FAKE_PREFLIGHT_*`, `--require-applied` for the restore gate via `FAKE_CHECK_*`); steps 81-90 are new, 63 and 73 were reworked.
- `recording_commit_inline_over(commit, record)` is the only product-code addition; `recording_commit` delegates to it. `tokio/sync` was added to the adapters dev-dependency tokio features (the test uses `Notify`).
- The CLI test registers the material in the Turso ledger (no topic stream) so the deletion effect is `Unproven`, not `TargetAbsent`; the S3 stub is an unsigned loopback HTTP thread. Passed on the first run; mutating the script's refusal threshold makes the self-test fail at step 81.
- `deferred-work.md`: the agent added a resolved line under the 8.14 section plus a new `## 8.15` section instead of editing existing lines (the 8.14 items lived only in the 8.14 plan's `deferred` list).
- Orchestrator corrections: `cargo fmt` re-wrapped the CLI test; one unused import removed from the factory test.
- Review patches (orchestrator): the self-test exit-code loop covers 1, 2, 11-18 and 125; the factory test holds the append whose effects are all outcomes (`is_outcome`) instead of "the second append"; the runbook no longer lists `unapplied` among the exits of this check, says the pre-check has no floor, and says the current release's CLI must print `unproven=`.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 24 rows — high 0, medium 0, low 18, false 6, maybe-false 0 (the lenses reported 29 findings: blind 13, edge 13, verification-gap 3; findings with one root cause share a row and name both lenses; the intent-alignment lens was descriptive; rows are in the order the lenses reported them)
- findings:
  - `[false]` `[reject]` Plan front matter contradicts its body (blind 1) — the record is written at finalization; boxes, notes, triage and result are filled in this pass.
  - `[low]` `[reject]` A set taken with `--accept-unproven-deletions` is indistinguishable from a clean one; prune may keep it as newest (blind 2; edge 1) — a manifest field is a manifest-format change (Never), the warning is printed, and the set is restorable once `recovery-resolve` runs, so it is not a lost set; the runbook says it is not restorable by itself.
  - `[low]` `[reject]` Automation cannot tell the unproven refusal from other failures (blind 3) — the message names the cause; a distinct exit code is a new contract for every `die`.
  - `[false]` `[reject]` The pre-promotion backup interaction is unaddressed (blind 4) — `scripts/pilot-release.sh` never invokes `pilot-backup.sh` (grep: comments only); the operator runs `backup --kind pre-promotion` by hand and can pass the option.
  - `[low]` `[patch]` The self-test covers only 11, 12, 14, 15, 16 for "any non-zero exit" (blind 5) — loop widened to 1, 2, 11-18, 125.
  - `[false]` `[reject]` Brittle `grep -c` and ordering assertions (blind 6) — the log holds only fake `docker` invocations, so the count is exact; the self-test also failed at step 81 under a mutation, showing the assertions are live.
  - `[low]` `[reject]` Fake fixtures drift from the real CLI output (blind 7; gap other 2) — the real line (`head`, `pending`, `unproven`) is pinned by `recovery_unproven.rs` through the binary and parsed by the unchanged `recovery_field`; `verify-pilot-backup.sh` runs real backups on a live stack when someone runs it (plan: not required here, recorded in deferred-work).
  - `[low]` `[reject]` Factory tests miss the rejected and failing-append paths (blind 8) — the outcome rules are the same code in both modes and are tested in `crates/application/tests/recovery_commit.rs`; the factories differ only in timing.
  - `[low]` `[patch]` The held append is the second call, not the outcome (blind 9; edge 4) — now selected by `is_outcome()` on every effect.
  - `[low]` `[reject]` The single-poll readiness and the `poll_once` after `select!` are fragile (blind 9; edge 2) — the in-memory ports never yield; a regression makes the test fail, which is the intent.
  - `[low]` `[reject]` Unbounded awaits can hang instead of failing (edge 3) — a hang-guard timeout is a wall-clock race the plan excludes; the application tests have the same shape.
  - `[low]` `[reject]` The CLI test covers only the refused route and pins message text (blind 10) — the accepted-after-backup route is covered on three backends in `recovery_deletion` and the e2e; the CLI binary's contract is the exit codes and ok-line fields, and the asserted detail text is the operator-facing hint the ticket names.
  - `[low]` `[reject]` S3 stub gaps: chunked bodies, `If-Match`, pagination, detached threads, `DefaultHasher` etag (blind 11; edge 5, 6, 7) — a test double for the exact requests of the pinned `object_store`; an unsupported request is a loud 501.
  - `[false]` `[reject]` `Stub::drop` can block forever (edge 8) — the wake-up connect is to the loopback listener the same process holds open; it cannot fail while the listener lives.
  - `[low]` `[reject]` Docs hygiene: run-specific path, line width, the 8.14 items not marked in place (blind 12) — A8 requires run-owned log paths in the plan; width is cosmetic; the 8.14 items lived only in the 8.14 plan's `deferred`, so a resolved line is the form available.
  - `[low]` `[reject]` `recording_commit_inline_over` naming and the shared `sync` dev-feature (blind 13) — the `_over` suffix means "over a given record" in both names; the feature is needed by `Notify`.
  - `[low]` `[patch]` The runbook's pre-check omits the floor the backup applies (edge 9) — sentence added to step 2.
  - `[low]` `[patch]` The runbook lists `unapplied` among the exits of a check that has no `--require-applied` (edge 10) — removed from both places.
  - `[low]` `[reject]` No re-read before the dump (edge 11) — the writers are stopped (the backup refuses otherwise); the export head comparison had the same property before this ticket.
  - `[false]` `[reject]` The with-db head is never compared to the export head directly (edge claim 12) — both are compared to the first check's head, which is the same comparison.
  - `[false]` `[reject]` A log scraper may depend on the old progress line (edge deletion 13) — repository grep finds none.
  - `[low]` `[defer]` `recording_commit` is not itself called by a test (gap 1) — filed disposition defer; the e2e covers the CLI side (frontmatter `deferred`).
  - `[low]` `[defer]` `pilot-backup.sh --self-test` is not run by xtask or CI (gap other 1) — pre-existing for this script (frontmatter `deferred`).
  - `[low]` `[reject]` The self-test comparisons are against a scripted fake, never the real CLI (intent lens, surface 1) — the real binary side is the CLI test; the live-stack rehearsal is `verify-pilot-backup.sh`.
- Intent-alignment lens: descriptive. Reading implemented: the override is a per-backup option (A2) next to the resolve procedure; the refusal also covers any failing or malformed with-db read; the CLI test uses a loopback stub rather than RustFS; the factory test pins the two public `_over` factories and the inline delegation by construction, not `recording_commit` itself.

## Design Notes

**Why the override exists:** a record can hold an unproven request that no `recovery-resolve` run can settle (writers cannot be stopped for a window, the live ledger is the very thing being backed up before a risky change). The 8.14 restore stays fail-closed for such a set, so accepting it loses nothing that a restore would have erased; the backup is better than none. The override is per invocation, loud and never reaches a failing check.

**Why with-db before export:** the writers are stopped and PostgreSQL is up at that point (`cmd_backup` refuses otherwise), so the `app` one-off container can read the database; a refusal then costs one command, not a dump and an object copy.

## Auto Run Result

**Done.** (status `done` as for every other ticket of the epic; the first pass patched only low entries, so no follow-up pass is owed: `followup_review_recommended: false`.)
- **Scope:** `scripts/pilot-backup.sh backup` now runs `recovery-check --with-db` (with the release record's floor) after the plain check and before `recovery-export`, the dump and the object copy, and refuses with exit 1 and nothing kept while `unproven` is above 0. `--accept-unproven-deletions` lifts only a normally read `unproven>0` (exit 0, ok line, valid head equal to the first check's, numeric count) with a warning; any failing or malformed read stays refused. The runbook gives the pre-backup procedure (`recovery-resolve`) and the option. The two 8.14 test gaps are closed: the CLI binary is driven against a hand-made record in a loopback S3 stub, and the two commit-hook factories are told apart over a record port whose outcome write is held.
- **Files changed:** `scripts/pilot-backup.sh` (check, option, self-test), `docs/pilot-operations.md` (Backups, Recovery record), `crates/adapters/src/recovery_s3.rs` (`recording_commit_inline_over`), `crates/adapters/Cargo.toml` (test target, tokio `sync` dev feature), `crates/adapters/tests/recording_commit_factories.rs` (new), `crates/cli/tests/recovery_unproven.rs` (new), `deferred-work.md`, this plan.
- **Review breakdown:** 29 lens findings in 24 rows: 4 rows patched (low), 2 deferred (low), 18 rejected with reasons (above; 6 of them false). No high or medium.
- **Verification (logs under `/tmp/b815`, `RUST_LOG=warn`):** `scripts/pilot-backup.sh --self-test` exit 0 (and exit 1 at step 81 when the refusal threshold is mutated); `cargo fmt --all -- --check` exit 0; clippy `-p ideapot-adapters --features s3,turso,pg --all-targets -D warnings` exit 0; clippy `-p ideapot-cli --all-targets -D warnings` exit 0; `cargo test -p ideapot-adapters --features s3 --test recording_commit_factories` exit 0 (2 tests); `cargo test -p ideapot-cli --test recovery_unproven` exit 0 (2 tests); `cargo xtask verify` exit 0 (first run, before the review patches; the run after the patches and this record is in the run report); `tickets.py status epic-audit-and-deletion` at finalization.
- **Residual risks:** the shell refusal is tested against a scripted fake `docker`, not the compose stack (`verify-pilot-backup.sh` was not run); `recording_commit` itself is pinned only by e2e; the S3 stub is not a real S3; an old release image whose CLI prints no `unproven=` makes backups refuse until the image is current; the self-test is not wired into CI.

## Verification

A8: original exit codes, run-owned logs under `/tmp/b815`, `RUST_LOG=warn`, inherited `CARGO_TARGET_DIR`.

**Commands:**
- `scripts/pilot-backup.sh --self-test` -- exit 0 (and shows nonzero exit for an unproven record, zero for a clean one)
- `cargo fmt --all -- --check`, clippy over `ideapot-adapters` (features `s3,turso,pg`) and `ideapot-cli` with `-D warnings` -- exit 0
- `cargo test -p ideapot-adapters --features s3 --test recording_commit_factories` and `cargo test -p ideapot-cli --test recovery_unproven` -- exit 0
- `cargo xtask verify` -- exit 0
- `tickets.py status epic-audit-and-deletion` -- no problems
