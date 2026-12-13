---
title: '13.3 Backup, restore and secret rotation: procedures and a synthetic rehearsal'
type: 'feature'
ticket: '3'
created: '2026-12-13'
status: done
baseline_revision: '4cc83a1'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** DF-2 requires PostgreSQL dumps and blob copies, one restore rehearsal before the pilot, and a secret rotation procedure; the pilot app stores attachments in an external, unbacked-up RustFS bucket (DF-8); the repository has no backup tool, no restore procedure and no secret rotation procedure. The parent epic (13, line 80) also requires a durable recovery record of shared-withdrawal, member-removal, scope-reduction and deletion effects, exported in the same AD-2 batch as the event, with a replay gate that keeps reads closed after a restore until the record's durable cutoff is applied. Scout133 found no implementation of that record or gate anywhere (events and projection checkpoints live only in PostgreSQL, so a restored old dump loses later withdrawals).

**Approach (awaiting the plan checkpoint):** see the decisions.

## Decisions (plan checkpoint: the user approved D1 split, D2 rclone, D4 PG password and session rotation on 2026-12-13; interval and retention: weekly, keep 12, plus before every promotion)

- **D1 Scope split.** Recommended: 13.3 keeps the backup set and mechanism, the restore procedure with reads kept closed and a compatibility check, session invalidation after a restore, secret inventory and rotation, and the rehearsal that proves them. The recovery record, the AD-2 export, the durable cutoff, the replay codec and the fail-closed gate move to a new entry 13.18 (non-hitl, risk high, `after [11]`), which also owns the interrupted-write drill; 13.17 (operator drill) and 13.10 (sweep) wait for 13.18, and epic 8's 8.7 reuses its codec for deletion. 13.3's verify keeps only what today's code can prove and says so.
- **D2 Backup mechanism.** Quiesce writers (the release script's stop), `pg_dump -Fc` through the pinned postgres service image, a full S3 object copy with a manifest (key, size, digest) using a pinned `rclone` image (MIT) into protected backup storage, then resume. A manifest check compares the copy with the bucket listing. Approved values: a scheduled backup every week keeping 12, plus one before every promotion (keeping the last 5 of those); the recovery record (13.18) must outlive every backup that can resurrect older state.
- **D3 Restore procedure.** Restore into a fresh isolated database with all serving processes stopped; run the diagnostic image's `cli db-state` against the target image's `--embedded` numbers before migrating; invalidate every restored session (a restored dump can resurrect a session revoked after the backup); restore the object copy into the bucket and verify digests; reopen through `pilot-release.sh` only after 13.18's gate exists (until then the document says reads stay closed on a restore unless the operator has re-applied post-backup revocations by hand, and the rehearsal proves only what is present in the restored data).
- **D4 Secret rotation.** Inventory in `docs/pilot-operations.md` for every credential with where it is read and what rotation costs: PostgreSQL password, `CURSOR_KEY` (rotation invalidates client and SSE cursors and persisted idempotency receipt cursors: not rotated in the pilot without a migration decision), OpenAI key, S3 key, TLS key and certificate, session tokens, account passwords, connector secrets (none in the pilot). The rehearsal rotates the synthetic PostgreSQL role password (`ALTER ROLE`, `.env`, recreate consumers) and proves a fresh connection with the old password fails; it also revokes a session and proves the old token is refused. The S3, OpenAI and TLS rotations are documented and left to 13.17 on the real host (no authority in the rehearsal stack rejects an old key).
- **D5 Rehearsal** `scripts/verify-pilot-backup.sh`, reusing the 13.11 rehearsal parts: seed synthetic data and an attachment, back up, change state, restore into a new project, verify counts and the attachment digest, session invalidation, compatibility refusal for an old image, the password rotation.

## Boundaries & Constraints

**Always:** secrets never committed or printed; backups go to a protected directory outside the repository and outside the RustFS volume; the restore never starts app, daemon or proxy by itself; a restore of a newer database into an older image is refused by the existing guard.

**Never:** claim that an old dump plus a manual replay proves the durable-cutoff or interrupted-write guarantees; prune Docker caches; touch the shared RustFS data of other projects.

## Code Map (planned)

`scripts/pilot-backup.sh` (backup, verify, restore), `scripts/verify-pilot-backup.sh` (rehearsal), `docs/pilot-operations.md` (backup, restore, rotation sections), README; no product code in 13.3 under D1 (13.18 holds it).

## I/O & Edge-Case Matrix (planned)

| Case | Result |
|---|---|
| Backup with writers running | refused: writers are stopped first |
| Object copy differs from the manifest | verify fails, backup marked bad |
| Restore into a non-empty database | refused |
| Restored database newer than the target image | refused by the guard |
| Restored sessions | all invalid until users log in again |
| Old PostgreSQL password after rotation | a fresh connection is refused |
| Revoked session token | refused |

## Tasks & Acceptance

- [ ] backup and verify script, restore script
- [ ] rehearsal script and documents
- [ ] re-slice: entry 13.18 and the `after` edges

## Implementation Notes

- Pins resolved on 2026-12-13 from Docker Hub: `rclone/rclone:1.76.1@sha256:62dae32d3bf7a5d665b6bdb184ae8a154f94a4ef3481de0172d9f25768166134`; the postgres image is the one already pinned in `docker-compose.yml` (`pg_dump`, `pg_restore`, `psql` come from it).
- The official postgres image trusts connections from 127.0.0.1 inside its own container: an old-password check must connect from ANOTHER container with `-h postgres`.
- 13.3's split: the recovery record and replay gate are entry 13.18 (new, 2026-12-13).

## Plan Change Log

- Entry 3 was split at the checkpoint (user approval 2026-12-13): the recovery record, AD-2 export, durable cutoff and the fail-closed replay gate are the new entry 13.18 (non-hitl, high, after 13.11, `plan_checkpoint`); 13.17 and 13.10 wait for 13.18; epic 8's 8.1 and 8.7 wait for 13.18 and reuse its codec. Entry 3's description and verify were narrowed to what today's code can prove.
- Approved values: a scheduled backup every week keeping 12, plus one before every promotion keeping the last 5.
- Restore keeps a marker (`restore-incomplete`) that makes `promote` and `rollback` refuse until a restore completes (review item); the restore does not start any serving process.

## Review Triage Log

All 21 review items were patched (none rejected):
- Locking (restore and rotation under the release lock, `compose up` refused while locked), incomplete-restore marker, ambiguous `ALTER ROLE` outcome keeps the staged password, env-write failure aborts before `ALTER ROLE`, symlinked lock files, exclusive `--save-old-to`, effective old password proven over TCP before a rotation.
- Compatibility uses the image's own numbers (assertion only for legacy images), decimal normalisation, manifest must carry both state numbers, full-archive read in `verify`, real directories only, non-empty check over all schemas, diagnostic image resolved before mutating, TCP readiness probe, handle bound as data.
- Rehearsal: negative assertions need a successful listing first, evidence audit scans after collecting logs and on failure.
- Docs: same-host restore overrides, TLS revocation wording, 13.17 requires the replay gate to pass; epic 8 tickets 8.1 and 8.7 now wait for 13.18.

## Design Notes

Scout133 (2026-12-13): the pilot has no independently durable recovery record or replay gate; deletion replay is epic 8.7; `cli` has only `blob-bucket create` for S3; the runtime image has no pg tools; PG row backs sessions as token digests; CURSOR_KEY encrypts ledger positions and persisted idempotency cursors.

## Verification

- `bash -n` and self-tests, the backup rehearsal on the production image, `cargo xtask verify`; no Rust expected.

## Auto Run Result

**Built.**
- `scripts/pilot-backup.sh`: `backup` (writers stopped, `pg_dump -Fc` through the pinned postgres service, full bucket copy with pinned `rclone` 1.76.1, manifest with sha256 of the dump and every object and the live `db-state`), `verify` (digests, no extra or missing objects, whole archive read), `prune` (dry run by default; keep 12 scheduled and 5 pre-promotion; only marked sets), `restore` (fresh isolated project only, compatibility checked twice, objects restored and verified, every restored session revoked, nothing is started).
- `scripts/pilot-secrets.sh`: `rotate-db-password`, `revoke-sessions`, `verify-old-password`, `check-password`.
- `scripts/pilot-backup-manifest.mjs`, `scripts/lib/pilot-guard.sh`, `scripts/verify-pilot-backup.sh` (rehearsal), `docs/pilot-operations.md` sections for backups, restore, secrets and the operator's 13.17 steps, and README.
- Re-slice: new entry 13.18 (recovery record and replay gate), narrowed entries 3 and 17, edges on 13.10 and epic 8.

**Verification (after the last edit):** `--self-test` of `pilot-backup.sh`, `pilot-secrets.sh`, `verify-pilot-backup.sh`, `pilot-release.sh`, `verify-pilot-ops.sh`, `verify-pilot.sh`; the full rehearsal `scripts/verify-pilot-backup.sh` on the production runtime image, three compose projects and the e2e RustFS: backup and verify, prune (dry run and apply, foreign directories untouched), state changed after the backup (a second topic and a second attachment), restore into a fresh project (event count equals the backup moment, the first attachment present with the same sha256, the second absent, every restored session revoked, nothing running, a second restore into the same project refused), restore of the same backup for an older image refused on the migration axis, incomplete-restore marker blocks `promote` and `rollback`, explicit `promote` of the restored project accepts a fresh login and refuses the pre-backup session token, synthetic PostgreSQL password rotated (old password refused on a fresh TCP connection, the stack healthy again), a revoked session refused, and the evidence directory audited for passwords and cookies. No Rust changed, so the cargo and e2e suites were not rerun.

**Not verified / residual risks:** the guarantees of the parent requirement (independently durable recovery record, durable cutoff, interrupted-write detection, replay gate): they are 13.18, and until it exists the documentation tells the operator to treat a restored instance as stale for sharing, members and withdrawn material. RustFS key rotation, OpenAI and TLS rotations are documented but not rehearsed (no authority in the stack rejects an old value). `CURSOR_KEY` is not rotated in the pilot (it invalidates cursors and persisted idempotency-receipt cursors). A restore into the same host needs the documented port overrides. `rclone` is a new pinned third-party image outside the Rust license gate.

