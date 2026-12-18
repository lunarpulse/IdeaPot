---
title: '8.35 파일럿 백업을 실제 이미지로 복구하고 결과를 기록한다'
type: 'bugfix'
ticket: '35'
created: '2026-12-18'
status: 'done'
baseline_revision: 'afd0d4494f7826959fdd7a9b79ab95de63023fe2'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-34-plan.md'
warnings: []
deferred:
  - summary: >-
      No real image shows an image that cannot prove deletion acceptance being refused before it erases (R1), and no 0021-format dump was restored.
    evidence: |-
      A refusal needs an image whose migration level is at least the dump's and whose recovery-check prints no unproven= token; the proof (8.14) predates migration 0022 (8.17), so no past revision has both, and a patched build is not a past release. The oldest dump the current backup procedure can make is 0022 (recovery-resolve needs 8.29). The refusal is covered by `scripts/pilot-backup.sh --self-test` steps 101-123 on a fake docker and by the 8.25 PostgreSQL test. Recorded in deferred-work.md, section 8.35.
    location: >-
      scripts/verify-pilot-backup.sh
    severity: medium (unverified)
  - summary: >-
      The restore of an older, unbound backup that covers a stored file completes only by the runbook's by-hand steps; the restore script deliberately has no bind step.
    evidence: |-
      p3-prev-restore (/tmp/b835/ev8): exit 1 with replay-failed (exit 17) after the migration to 23 and after the accepted request's text and file were already erased; deletion-store check 22 unbound, bind --confirm-original-store, recovery-apply and recovery-check --with-db --require-applied then pass. A script-side bind would state the operator's "original store" confirmation by itself (8.30).
    location: >-
      scripts/pilot-backup.sh
    severity: low
---

<intent-contract>

## Intent

**Problem:** The rehearsal `scripts/verify-pilot-backup.sh` copies the worktree's `.env` into its run-owned `stack.env`; an `.env` without `TRACER_SCOPE_ADMIN_PASSWORD` (a required `:?` key of `docker-compose.yml`) stops it at `p1-up`, so no real-image backup, restore, refusal and evidence audit has been observed since 8.25, 8.29 and 8.30 (recovery-check `unproven=`, resolve-before-export, blob-store binding). Nothing in `cargo xtask verify` ties the compose-required keys to the generators of run-owned env files.

**Approach:** Generate the run-owned `stack.env` from a shared helper that copies the operator's `.env`, generates every missing password afresh per run and refuses a missing operator input by name; declare each generator's supplied keys in script arrays and let a static check in `cargo xtask verify` compare them with the `:?` keys. Then run the rehearsal on the real images, fix script/ops defects it uncovers (including whether restore needs a blob-store bind step), and record the evidence.

## Boundaries & Constraints

**Always:** The worktree `.env` is never written; no secret is printed, committed or left in the evidence (the audit scans the generated values too); `stack.env` is 0600; one compose stack at a time, only run-owned project names/volumes/images, torn down at exit; the rehearsal follows the runbook (bind the original install before its first backup, restore a bound backup to completion); a failed run is never recorded as PASS.

**Never:** No product (Rust application/adapter) behavior change; no edit of `.env`; no new release-build system for old revisions beyond reusing the rehearsal's existing build/dump steps; a product defect beyond scripts/docs/env generation is recorded as a deferred item with its failing reproduction instead of fixed here.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| HAPPY_PATH | `.env` lacks `TRACER_SCOPE_ADMIN_PASSWORD`, shell has none | `stack.env` 0600 holds every generated and operator key, the missing password is new per run, `.env` unchanged | No error expected |
| OPERATOR_MISSING | `.env` lacks `POSTGRES_PASSWORD`, `CURSOR_KEY` or the e2e S3 secret | generator exits non-zero naming the key (never a value) | script exits 2 before any compose call |
| GUARD_GENERATOR_DROPS_KEY | one generator's declaration loses a compose `:?` key | `xtask verify` fails naming that generator and key | other generator unaffected |
| GUARD_NEW_REQUIRED_KEY | compose gains a `:?` key nobody declares | fails for every generator, naming the key | operator-input declaration makes it pass |
| REHEARSAL | real images, bound original store | all stages in `pilot-backup-summary.tsv` are 0, teardown clean, exit 0 | any failing stage fails the run |

</intent-contract>

## Code Map

- `scripts/verify-pilot-backup.sh` -- the rehearsal; `.env` -> `stack.env` copy (section 2), `p1_up`, `audit_evidence`.
- `scripts/verify-pilot-ops.sh` -- second run-owned-environment rehearsal; reads the same stale `.env`.
- `scripts/pilot-backup.sh` -- backup/restore; `docs/pilot-operations.md` (Backups, Restore, Connecting the blob store, Backup and secrets rehearsal).
- `docker-compose.yml`, `docker-compose.pilot.yml` -- the `${NAME:?` required keys.
- `xtask/src/main.rs` (`cmd_verify`, `run_meta_guard`), `xtask/src/registration.rs` -- module/PC style to follow.
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- section for this ticket.

## Tasks & Acceptance

**Execution:**
- [x] `scripts/pilot-run-env.sh` -- sourced helper `write_run_env <env> <dest>` with arrays `run_env_generated` and `run_env_operator`; `--self-test` -- one place for the generation rule
- [x] `scripts/verify-pilot-backup.sh`, `scripts/verify-pilot-ops.sh` -- use it, read values from the run-owned file, unset the keys from the shell, declare `run_env_exported`; audit scans generated values; backup rehearsal binds the store before the first backup -- the stale-env failure
- [x] `xtask/src/compose_env.rs`, `xtask/src/main.rs` -- static check plus positive control; helper self-test in verify -- AC2
- [x] `docs/pilot-operations.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- claims that no longer match, rehearsal result, restore/bind decision
- [x] `scripts/verify-pilot-backup.sh` -- deletion-restore steps (second pass, see Design Notes) -- the rehearsal observed no accepted deletion (`deletions=0`), so the acceptance-proof and erasure paths of 8.14/8.25/8.29 were not exercised on real images
- [x] `scripts/verify-pilot-backup.sh` -- previous-image dump and restore stages (third pass, see Design Notes) -- real older-format dump restored by the current image: migrate first, then the replay; the documented older-backup (unbound) path
- [x] run the rehearsal on real images to its final PASS and fix script/ops defects it shows

**Acceptance Criteria:**
- Given an `.env` without `TRACER_SCOPE_ADMIN_PASSWORD` and an empty shell, when the rehearsal starts, then `stack.env` (0600) has every compose-required key, the password is generated per run and the `.env` bytes are unchanged.
- Given a compose `:?` key a generator does not supply or document as an operator input, when `cargo xtask verify` runs, then it fails naming generator and key; a control supplying every key passes.
- Given the real images, when `scripts/verify-pilot-backup.sh <repo> <evidence-dir>` runs, then every stage of `pilot-backup-summary.tsv` is 0, the owned projects, volumes and images are gone and the exit code is 0.

## Implementation Notes

- Route `full`; the implementing subagent was `omp -p` (edit-only: read/edit/write/grep/glob), one blocking child per pass; the orchestrator ran every formatter, compiler, script and the rehearsals. Passes: (1) run-owned env helper, both generators, xtask check, docs; (2) deletion-restore steps; (3) previous-image dump/restore stages; (4) file-backed deletion and `ATTACHMENT` line in `scripts/pilot-ops-client.mjs`; (5) per-kind BuildKit target-cache id for the older-image builds; (6)-(7) the assertions the real runs showed wrong (see below); (8) the review patches; (9) revert of the one wrong review patch.
- Real-image runs (all under `/tmp/b835/ev<N>`, logs `run<N>.log`): ev1 PASS on the unchanged flow plus the env fix (`deletions=0`); ev2 PASS with the deletion steps (`deletions=1 erased=1` replayed); ev3 failed at `p3-prev-restore` (exit 0: a text-only older dump restores without a binding, so the expectation of exit 17 was wrong); ev4 failed in `images` (E0432/E0407: the Docker host's shared `/src/target` BuildKit cache let cargo reuse another revision's artifacts for the HEAD build; fixed in the script with an own cache id per older build, plus a one-time `touch` of this checkout's tracked sources to force the contaminated cache to rebuild); ev5 failed at `p3-prev-restore` (the refused replay had already erased the accepted request's text: only the confirmation is gated by the binding); ev6 failed at the same stage (the file object is deleted too, `BoundBlobEraser::delete` passes through); ev7 PASS; ev8 PASS after the review patches (final). `verify-pilot-ops.sh` also passed on a real stack (`/tmp/b835/evops`, exit 0).
- A review patch that refused a `replace-with-` placeholder in an operator key broke this workstation's own `.env` (`POSTGRES_PASSWORD=replace-with-...`, kept by `prepare_ci_env`): the run stopped at exit 2 in the helper, the patch was reverted (the triage row is `false`) and a self-test assertion now pins that such a value is kept as given.
- Decision (restore needs no bind step): evidence ev8 `p2-restore` (bound backup restores without a bind) and `p3-prev-restore` (an older, unbound set stops with exit 17 only when the request covers a stored file; the runbook's by-hand proof then completes); a restore script that bound the store by itself would state "this is the original store" for the operator and contradict 8.30. Recorded in `deferred-work.md` (8.35).
- Not observed on a real image: R1 (a migration-compatible image that cannot prove acceptance, refused before erasing) and a 0021-format dump; why is in `deferred-work.md`. Observed instead: the isolated database is migrated by the target image before the replay, and the replay of accepted requests, on the current-level backup and on the 0022 dump of the previous image.
- Files: `scripts/pilot-run-env.sh` (new), `scripts/verify-pilot-backup.sh`, `scripts/verify-pilot-ops.sh`, `scripts/pilot-ops-client.mjs`, `xtask/src/compose_env.rs` (new), `xtask/src/main.rs`, `README.md`, `docs/pilot-operations.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 33 findings — high 0, medium 5, low 19, false 9, maybe-false 0
- findings:
  - blind 1 `[low]` `[patch]` quoted `.env` values are stripped only inside the helper — the runbook says values are plain `KEY=value`; removed `run_env_plain` so validation, generation and consumers read the same raw value.
  - blind 2 `[false]` `[reject]` a `replace-with-` operator value passes — refuted: this workstation's `.env` holds `POSTGRES_PASSWORD=replace-with-...`, `prepare_ci_env` preserves an existing `.env`, and refusing it stopped the rehearsal (first attempt of run 8, exit 2); the patch was applied and reverted, a self-test now pins acceptance.
  - blind 3 `[low]` `[reject]` other `.env` syntax (comments, `export`, CRLF) is unhandled — documented limitation shared with `scripts/pilot-secrets.sh`; supporting it adds a parser.
  - blind 4 `[medium]` `[patch]` the audit does not scan the operator secrets while the docs say "no other password of the run-owned environment file" — `audit_evidence` scans every `run_env_operator` value too.
  - blind 5 `[low]` `[patch]` the previous image is "parent of the newest migration" and breaks with the next migration — pinned to the commit that added the `blob_store_binding` migration.
  - blind 6 `[low]` `[reject]` `isolate_target_cache` can no-op silently and its id is fixed — the older worktree is a fresh checkout (newer mtimes than any artifact) and both known revisions built in runs 5-8; a guard adds branches for a Dockerfile form that does not exist.
  - blind 7 `[low]` `[patch]` the file-key absence and the marker may come from earlier project-3 state — the restore's own check "bucket listing equals the manifest (1 object(s))" and the manifest assertion in `p4-prev-dump` ground the key; added a pre-state assertion and removal of the stale `restore-cutoff-accepted`.
  - blind 8 `[low]` `[patch]` README says three projects, header labels (i)/(j) disagree, the table row looks cut off — README and labels fixed; the row is complete in the file (the view truncated a long line).
  - blind 9 `[false]` `[reject]` the plan record is unfinished and the result is missing — the plan was in review; the record, `deferred-work.md` and the evidence paths are written at finalize.
  - blind 10 `[low]` `[reject]` xtask path `.`, only two compose files, exports checked only at runtime, duplicated array — `registration::run_check` reads relative paths the same way and runs from the repo root; the runtime `declare -p` loop in each generator covers exports; the arrays are per generator by design.
  - blind 11 `[low]` `[reject]` self-test gaps (CRLF, comment-only key, empty dir, `line_before` first occurrence) — none is reachable from a `.env` the runbook allows or changes a verdict.
  - edge 1 `[low]` `[patch]` the EXIT trap runs compose calls without a run-owned env file after a helper failure — cleanup and audit now run only when `stack.env` exists.
  - edge 2 `[medium]` `[patch]` audit does not cover the operator secrets — same root cause and fix as blind 4.
  - edge 3 `[low]` `[patch]` quoted values diverge between validation and consumers — same as blind 1.
  - edge 4 `[false]` `[reject]` placeholder operator key accepted — same refutation as blind 2.
  - edge 5 `[low]` `[reject]` silent no-op of the Dockerfile rewrite — same as blind 6.
  - edge 6 `[false]` `[reject]` fixed cache id reuses a stale cache from another revision — an older worktree is a fresh checkout, so cargo rebuilds; the shared-id contamination only happened across revisions in the shared default cache (run 4).
  - edge 7 `[low]` `[patch]` absence passes vacuously — same as blind 7.
  - edge 8 `[low]` `[patch]` leftover state of `p3-import-record` in `state3` — same as blind 7.
  - edge 9 `[low]` `[reject]` `marker_count` covers only `topic_content.body` — the stored text bodies live only there (`migrations/0007_tracer.sql`); the docs say "stored body".
  - edge 10 `[low]` `[reject]` `${NAME?msg}` and `$${` forms are not parsed — the compose files use only `:?`; a different form is not in use.
  - edge 11 `[low]` `[reject]` check reads `.` — same as blind 10.
  - edge 12 `[false]` `[reject]` the previous image under HEAD's config and compose files may fail — refuted by `p4-prev-dump` passing in runs 7 and 8.
  - edge 13 `[false]` `[reject]` up to four stacks run concurrently — the rehearsal always held three projects; the assignment's "one stack at a time" means one rehearsal at a time, and the host ran it without contention.
  - gap 1 `[medium]` `[patch]` `verify-pilot-backup.sh --self-test` is not in `cargo xtask verify` — added "Pilot backup rehearsal self-test".
  - gap 2 `[medium]` `[patch]` audit claim wider than the scan — same as blind 4.
  - gap 3 `[false]` `[reject]` placeholder accepted for operator keys — same refutation as blind 2.
  - intent 1 `[low]` `[reject]` the static check reads declared arrays and the operator list is shared by both generators — each generator verifies its exports at runtime and the shared list is the documented operator input list.
  - intent 2 `[low]` `[reject]` "every required variable present" is checked statically only — ev1-ev8 ran real Compose on the generated `stack.env`.
  - intent 3 `[false]` `[reject]` the PASS and evidence are not in the diff — recorded in `## Auto Run Result` and `deferred-work.md`.
  - intent 4 `[medium]` `[defer]` R1 (an image that cannot prove acceptance refused before it erases) is not observed on a real image, and the older-dump replay refuses after erasing — no history revision has migration level of the dump and no `unproven=` (8.14 predates 0022), a tampered build is not a past release; the refusal after erasure is the 8.30 design (only the confirmation is gated). Deferred item below; `deferred-work.md` 8.35.
  - intent 5 `[low]` `[defer]` the dump is 0022 rather than 0021 and its restore completes only by hand — the current backup procedure needs `recovery-resolve` (8.29), so 0022 is the oldest it can produce; the by-hand completion is the runbook's path and the restore script has no bind step by decision (see Implementation Notes).
  - intent 6 `[false]` `[reject]` no run-specific record in the diff — same as intent 3.

## Design Notes

- `scripts/pilot-run-env.sh` (sourced; also runnable as `--self-test`, guarded by `BASH_SOURCE == $0`, no side effect when sourced). Two plain bash arrays, one name per line or space separated, `#` comments allowed, no other `run_env_generated=(`/`run_env_operator=(` text in the file: `run_env_generated` = `TRACER_OWNER_PASSWORD TRACER_OBSERVER_PASSWORD TRACER_CONSULTANT_PASSWORD TRACER_SCOPE_ADMIN_PASSWORD DEMO_JIMIN_PASSWORD DEMO_JUNHO_PASSWORD DEMO_MINSEO_PASSWORD`; `run_env_operator` = `POSTGRES_PASSWORD CURSOR_KEY IDEAPOT_E2E_S3_SECRET_ACCESS_KEY`. `write_run_env <source-env> <dest>`: `umask 077`, copies the source lines, appends `KEY=$(openssl rand -hex 16)` for each generated key whose last value in the source is empty, absent or starts with `replace-with-`; every operator key must have a non-empty last value, else print `run env: <KEY> is required in <source>` (name only) and return 1; ends with `chmod 0600`; never touches the source. Compose reads the last duplicate.
- Each generator (`verify-pilot-backup.sh`, `verify-pilot-ops.sh`) sources the helper, calls `write_run_env .env "$run/stack.env"`, exports `COMPOSE_ENV_FILES=$run/stack.env`, `unset`s every generated and operator key from the shell before that (a shell value beats an env file in Compose), reads its values for its own exports from `stack.env`, and declares a bash array `run_env_exported=( ... )` listing exactly the compose-required keys it `export`s itself (the `IDEAPOT_S3_*`, `IDEAPOT_RECOVERY_S3_*`, `IDEAPOT_PILOT_*` keys of its section 2, kept in step with the exports).
- Static check (xtask): required = every `${NAME:?` in `docker-compose.yml` and `docker-compose.pilot.yml`; for each generator the supplied set is helper `run_env_generated` ∪ `run_env_operator` ∪ the generator's `run_env_exported`, and the generator must contain `pilot-run-env.sh`. Failure text names the generator path and the key. Positive control: fixtures for clean pass, a key dropped from one generator's exported array, a new required key nobody declares, and the same new key listed as an operator input (passes).
- Deletion-restore steps (second pass, scripts/verify-pilot-backup.sh only). Run 1 of the unchanged flow passed on real images (`/tmp/b835/ev1`) with `deletions=0` everywhere, so add: (a) in `p1_up`, after the observer admission, register a text material through `admin workbench --as tracer_owner --command <file>` (the file is written under `$run/cmd` and mounted read-only at `/cmd`; JSON `{"command_id": <uuid>, "topic_id": <topic>, "action": {"RegisterMaterial": {"filename": "rehearsal.md", "title": <t>, "body": <body containing a run-unique marker of 16+ characters>, "audience": "Topic members", "original_location": null, "source_revision": null, "authored_at_micros": null}}}`; stdout is JSON with `target_id`) and assert the marker is in `topic_content.body` (`psql_value`) exactly once; (b) in `p1_change`, before the member removal, request its deletion (`{"RequestMaterialDeletion": {"material_id": <target_id>}}`, new command id), assert exit 0, a `deletion-removal: stage=` line (closed codes only, print it), and the marker count in project 1's `topic_content` is 0; the later `recovery-check` must report `deletions` of at least 1 (use `kv`); (c) in `p2_restore`, after the restore, the `restore: recovery-apply: ok` line reports `deletions=` at least 1 and `erased=` at least 1, the marker count in project 2 is 0, and `recovery-check --with-db --require-applied` in `p2_gate` still reports `pending=0` and `unproven=0`; (d) in `p3_import_record` the backup-only record does not hold the request, so the marker count is 1 there (the residual the warning names). The marker is never printed and is added to the evidence audit patterns. Update the `docs/pilot-operations.md` rehearsal paragraph accordingly.
- Previous-image stages (third pass, scripts/verify-pilot-backup.sh). Run 2 (`/tmp/b835/ev2`, all stages 0, `deletions=1 erased=1` replayed) restored a dump of the same migration level. Epic Note: reuse the existing build and dump procedures for an older-format dump. The backup procedure needs `recovery-resolve` (8.29), so the oldest image it can dump is the revision just before the newest migration (here the parent of the commit that added `migrations/0023_blob_store_binding.sql`: migration 0022, no `deletion-store`): (1) `build_images` also builds `ideapot-pilot:$tag_prev` from `prev_rev` = the parent of the commit that added the highest-numbered migration file of this HEAD (`git log --diff-filter=A`, like `old_rev`), in its own `git worktree` removed after the build and at exit, run-scoped tag removed at exit, recording its migration max (`highest_migration`, must be below this HEAD's); (2) a fourth project (`ports[4]`, `s3_ports[4]`, `state4`, `compose-4.yml`, in every `for n in 1 2 3` loop: setup, audit logs, cleanup, final teardown) whose Compose uses image `$tag_prev` (`use_project` must set `IDEAPOT_PILOT_IMAGE` per project; read `scripts/pilot-release.sh` to see how the image reaches Compose and make the CLI runs of `rcli`/`seed_topic`/the workbench helpers use it too); (3) stage `p4-prev-dump` after `p3-import-record` and before `p1-rotate`: project 4 `infra_up`, `recovery-init`+`promote` of `$tag_prev` through the release script, `seed_topic` (it overwrites `topic_id`; p1-rotate does not use it), register a marker material (a new marker; the existing helpers, then `marker`/`material_id` are the project-4 values), stop the writers, `bk backup <prev_backup_root>` (a second `mktemp -d` outside the checkout, removed at exit, same `--kind scheduled`), restart the writers, request the material's deletion, check the project-4 marker count is 0, `recovery-export` the full record to `$run/record-prev-full`, read its head with `recovery-check`, stop the writers, `down -v` project 4; (4) stage `p3-prev-restore` in project 3 (`down -v`, `infra_up`, `recovery-import` of `$run/record-prev-full`): `bk restore <prev dump> --image ideapot-pilot:$tag_a` must exit 1 because the restored ledger has no blob-store binding, and its output must show the isolated database migrated by the target image before the replay (`restore: migrated the restored database to migration <HEAD max> with the target image`), the `deletion-store` hint and `INCOMPLETE`, never `GATE-RETURNED`; the marker file `restore-incomplete` stays, `release promote $tag_a` refuses with `did not complete`, nothing serves (`assert_stopped`), and the original stays (project-3 marker count 1, nothing erased). Then the runbook's by-hand proof of an older set in that isolated project, each command's exit and token asserted: `deletion-store check` exit 22 (`unbound`), `deletion-store bind --confirm-original-store` exit 0 (`ok bind store=`), `recovery-apply --expected-head <manifest recovery_head of the prev dump>` exit 0 with `deletions` and `erased` at least 1, `recovery-check --with-db --require-applied --expected-head <full head>` exit 0 with `pending=0` and `unproven=0`, marker count 0; the marker file still stays (the instance is not reopened through the script). Both new markers are never printed and join the evidence audit. Update the script header "Flow" comment and `docs/pilot-operations.md` (rehearsal paragraph; the table row of Connecting the blob store that says an older set is proven only by hand may state that the rehearsal ran that path).
- Run 3 (`/tmp/b835/ev3`) finding: every stage up to `p4-prev-dump` passed; the previous image's dump (migration 22, one text material with an accepted deletion in the full record, NO attachment) restored with exit 0: the isolated database was migrated 22 -> 23 before the replay and `deletions=1 erased=1` applied without any binding, because a text-only erasure needs no blob-absence proof. So the bind refusal (8.30) only bites when the request covers a stored file. Fourth pass: in `p4-prev-dump` additionally upload an attachment (`client upload` printing, after `SHA256`, one more line `ATTACHMENT <json>` with the upload response body: change `scripts/pilot-ops-client.mjs` `upload` accordingly and its usage comment, `upload_attachment` records it in `up_attachment`), register a second material from it (`RegisterMaterial` with `filename` `file-memo.pdf`, a title, empty `body`, `attachment` set to that JSON object) before the backup, and request ITS deletion too after the backup (same step as the text material; the project-4 deletion request of a file whose key is read through the prev image's own store). `p3-prev-restore` then expects the restore to stop: exit 1, migrated-before-replay lines, `recovery-apply FAILED ... (exit 17)` with the `deletion-store` hint, `INCOMPLETE`, no completion line, marker `restore-incomplete` stays, `promote` refuses, nothing serves, both originals stay (text marker count 1 and the file's key still listed in project 3's bucket via `client s3-keys` with the file key; the key comes from the upload and is known in the bucket because the dump's objects were copied back). Then the by-hand proof asserts as before plus: after the replay the text marker count is 0 and the file's key is no longer in project 3's bucket listing. If the real output differs from these expectations in wording only, fix the assertion to the observed wording (the logs are in `/tmp/b835/ev3/p3-prev-restore.log`); if the behaviour differs, report it instead of bending the assertion.
- Rehearsal: after `promote` and before the first upload in `p1_up`, run `deletion-store bind` (empty store, no `--confirm-original-store`) and `deletion-store check` (`state=bound`), as the runbook's new-installation path does; restore must then finish without a bind step. If the run shows a restore needs one, decide from the evidence.

## Verification

(Results: `## Auto Run Result`.)

**Commands:**
- `cargo xtask verify` -- expected: ALL GUARDS PASSED
- `scripts/pilot-backup.sh --self-test`, `scripts/pilot-run-env.sh --self-test`, `scripts/verify-pilot-backup.sh --self-test`, `scripts/verify-pilot-ops.sh --self-test` -- expected: exit 0
- `scripts/verify-pilot-backup.sh <repo> <evidence-dir>` -- expected: exit 0, all stages 0

## Auto Run Result

- Summary: the pilot backup rehearsal now runs on real images to its final PASS. Its run-owned `stack.env` (0600) is built by the new `scripts/pilot-run-env.sh` from the untouched `.env`: missing/empty/placeholder `TRACER_*`/`DEMO_*` passwords (incl. `TRACER_SCOPE_ADMIN_PASSWORD`) are generated per run, missing operator inputs stop the run by key name; both rehearsals use it through `COMPOSE_ENV_FILES`. `cargo xtask verify` compares every `${NAME:?` key of the two compose files with each generator's declared keys and fails naming generator and key (mutations shown on the real files and reverted). The rehearsal gained the runbook's bind-before-first-backup, a recorded and replayed accepted text deletion, and a previous-image (migration 0022) dump restored by the current image (migrate first, refused replay exit 17, the runbook's by-hand completion). Decision: the restore script needs no bind step.
- Files changed: `scripts/pilot-run-env.sh` (new), `scripts/verify-pilot-backup.sh`, `scripts/verify-pilot-ops.sh`, `scripts/pilot-ops-client.mjs`, `xtask/src/compose_env.rs` (new), `xtask/src/main.rs`, `README.md`, `docs/pilot-operations.md`, `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`, this plan.
- Review: 33 findings from four lenses (blind-hunter, edge-case-hunter, verification-gap, intent-alignment); patch rows 12 (low 8, medium 4: operator-secret audit scope [3 rows, one root cause], `verify-pilot-backup.sh --self-test` outside `cargo xtask verify`), deferred 2 (R1 not observable on a real image; 0022 dump and by-hand completion) in the plan frontmatter `deferred`, rejected 19 with reasons in the triage log (9 `false`, among them the placeholder-refusal finding whose patch broke this workstation's `.env` and was reverted). `followup_review_recommended: true`: two distinct medium entries were patched (audit scope, self-test in verify) and the patched script ran only in the final rehearsal, no lens re-read the patches.
- Real-image rehearsal: `scripts/verify-pilot-backup.sh /home/lunarpulse/dev_ws/IdeaPot /tmp/b835/ev8` exit 0, `pilot-backup-summary.tsv` (`/tmp/b835/ev8`): images 46 s, p1-up, p1-backup, p1-prune, p1-change, p2-restore, p2-gate, p3-refuse-old, p3-marker, p2-serve, p3-import-record, p4-prev-dump, p3-prev-restore, p1-rotate, evidence-audit — all 0. Teardown: no `verify-bk` container, volume, `rehearsal-` image tag, run directory, backup root or extra worktree remained; `.env` md5 unchanged; audit "no database or run-owned password and no session token in 25 file(s)". Observed paths: bind before the first upload; restore of the bound backup without a bind step (`migrated ... to migration 23`, `recovery-apply: ok ... deletions=1 erased=1`, `pending=0 unproven=0`); backup order check, `recovery-resolve` (`accepted=0`), check; old image refused on the migration axis (not counted as R1); previous-image 0022 dump: migrated to 23, `replay-failed (exit 17)`, marker kept, promote refused, by-hand bind/apply/check passed. Not observed on a real image: R1 and a 0021 dump (deferred). Earlier runs `/tmp/b835/ev1`-`ev7` (failures ev3-ev6 and their fixes are in Implementation Notes). `scripts/verify-pilot-ops.sh` on a real stack: `/tmp/b835/evops` exit 0.
- Verification (`RUST_LOG=warn RUST_BACKTRACE=0`, inherited `CARGO_TARGET_DIR`, final tree): `cargo fmt --all --check` exit 0; `scripts/pilot-backup.sh --self-test` exit 0; `scripts/pilot-run-env.sh --self-test` exit 0; `scripts/verify-pilot-backup.sh --self-test` exit 0; `scripts/verify-pilot-ops.sh --self-test` exit 0; `cargo xtask verify` exit 0 in 35 s (`/tmp/b835/xtask3.log`, "ALL GUARDS PASSED"); `tickets.py status epic-audit-and-deletion` problems null. Mutations on the real files, each reverted: dropping `IDEAPOT_PILOT_BIND` from `scripts/verify-pilot-ops.sh`'s `run_env_exported` made `cargo xtask verify` exit 1 with "scripts/verify-pilot-ops.sh supplies no value for the compose-required key IDEAPOT_PILOT_BIND"; adding `IDEAPOT_NEW_REQUIRED:?` to `docker-compose.pilot.yml` exit 1 naming both generators (`/tmp/b835/mut1.log`, `mut2.log`).
- Residual risks: R1 and the 0021 dump are only covered by the fake-docker self-test and the PostgreSQL test; `recovery-resolve` with `accepted>=1` was not seen on a real image (no request before the backup); the evidence directories are under `/tmp/b835` (not in the repository); the BuildKit cache volumes `ideapot-rehearsal-old|prev-target` stay on the Docker host (nothing is pruned); this checkout's tracked sources were `touch`ed once to force the contaminated shared cache to rebuild (content unchanged).
