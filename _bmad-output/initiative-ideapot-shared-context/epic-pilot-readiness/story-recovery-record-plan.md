---
title: '13.18 Recovery record: content-free restriction effects kept outside the database, and the fail-closed replay gate'
type: 'feature'
ticket: '18'
created: '2026-12-13'
status: done
baseline_revision: 'c9495c3'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 1
followup_review_recommended: true
context: ['{project-root}/CONVENTIONS.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-pilot-readiness/epic-pilot-readiness.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/architecture-ideapot-shared-context/architecture-ideapot-shared-context.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** A restored old dump brings back access that was withdrawn, removed or restricted after the backup. The architecture (copies and backups row, D81) requires a content-free recovery record kept outside the database, produced with the canonical events, and a gate that opens reads only after the record's continuity up to an independently confirmed cutoff is proven (missing, corrupt, stale or unexported stretches keep reads closed). Nothing of this exists (13.3 documents a manual "treat the restored instance as stale" rule).

**Approach (awaiting the plan checkpoint):** see the decisions.

## Decisions (plan checkpoint: the user approved D2 write-ahead, D3 separate bucket, D7 member removal as the reduction, D5 recovery replay, all as recommended, on 2026-12-13)

- **D1 Where the effects come from.** One `domain` module (`recovery`) owns the versioned, content-free effect schema and a pure projection from the source events to effects: `ShareStopped`, `TopicMemberRemoved`, `MaterialWithdrawn`, `MaterialAccessLost`, `SharingAdminRevoked`, `DataProcessingApprovalRevoked`. Each effect carries kind, subject and recipient, material or share id, topic id, content version where relevant, the cause event id, the actor and the time; never a reason body. It never grants anything.
- **D2 Export protocol (the central choice).** Recommended: **write-ahead intent**. In the application's commit step, before `CommitPort::commit` for a batch that holds restricting events, the effects are appended to the external record and acknowledged; only then the canonical commit runs. If the record store cannot acknowledge, the restricting command fails (nothing is committed) with a retryable error. This closes the interrupted-write window by construction: a crash after the intent and before the commit leaves an intent without a committed cause (a restore applies a restriction that never happened: the safe direction), a crash after the commit leaves both. The external record is complete without a witness for the live database, which an outbox alone cannot give (a commit made after the last dump and never exported leaves no trace when the database is lost).
- **D3 Record format and store.** Ordered, immutable segments (one object per acknowledged batch): format version, installation id and epoch, strictly increasing external sequence number, previous-segment digest, the effects, own digest. The head (last sequence and digest) is read back after every write (durable position = read-back verified, not "put returned"). A separate bucket, credentials and retention, outside the attachment bucket and outside the database; the record is copied next to every backup and kept until the oldest backup that could resurrect an earlier state is gone. Physical location and credentials: operator decision (see the questions).
- **D4 Cutoff and continuity.** The cutoff of a restore is the head of the external record read at restore time; the proof is the unbroken chain of sequence numbers and digests from the installation's genesis segment up to that head, each segment a valid known codec version. A missing record, an unknown version, a digest or sequence break, or a head older than the last head the operator recorded in the restore request (the head seen at the last backup, kept in the backup manifest) refuses.
- **D5 Replay.** A dedicated recovery path in the application (not the user command handlers) applies each effect after the dump to the restored database offline: an effect whose cause event is already in the restored ledger is skipped; otherwise it appends the same event type as a new ledger event (with the original actor in the existing field, a recovery cause marker where the schema allows, a deterministic idempotency key from the effect), folded into the same projections; an effect whose target (share, member, material) does not exist in the restored data is a no-op and creates nothing. Replay is resumable and idempotent. It uses the same codec and fixtures as epic 8's 8.7.
- **D6 Gate.** `cli recovery-check` (read only; exit non-zero with the reason) and `cli recovery-apply` (check, then replay) run offline against the stopped stack: `scripts/pilot-backup.sh restore` calls them and clears its restore marker only after they succeed; `scripts/pilot-release.sh promote` and `rollback` refuse while the marker is present; `compose up` for service starts is fenced too.
- **D7 Participation-scope reduction.** The code has no event that only reduces a participant's scope (accepted scope objections add relatedness; removal removes membership and relatedness). Recommended: the effect set covers member removal (which includes relatedness) and the codec reserves a `ScopeReduced` kind that nothing emits yet; adding a reduction command is a separate product decision.

## Boundaries & Constraints

**Always:** effects are content-free and only restrict; commit atomicity, idempotency and the hash chain of the ledger stay intact; memory, PG and Turso behave the same (conformance); the pilot default stays safe: when the record store is unconfigured on the pilot profile, restricting commands fail rather than silently skip.

**Never:** put reasons, titles or bodies in the record; open reads after a gate failure; treat file presence or successful read of a segment as proof; invent a reduction event.

## Build in five batches (each reviewed and gated before the next)

1. **Domain**: `recovery` module, versioned effects, projection from events, golden vectors and replay fixtures shared with 8.7.
2. **Port and commit hook**: `RecoveryRecordPort` (append with acknowledged head, read head, read range), the hook in the application commit step for restricting events, in-memory fake with fault injection (fail before ack, crash after ack before commit, crash after commit), service tests.
3. **Store**: S3 segment store (create-only objects, read-back verification, chain), config and daemon/server wiring, record copy into backups, conformance additions.
4. **Gate and replay**: `recovery-check` and `recovery-apply`, restricted recovery application path, PG and Turso projection folding, deny-after-replay tests.
5. **Integration**: restore and release script wiring, the drill (old dump plus later withdrawal, member removal, material withdrawal; missing, corrupt, truncated, reordered, stale record; interrupted writes), docs, README, full PG and Turso e2e.

## I/O & Edge-Case Matrix (planned)

| Case | Result |
|---|---|
| Restricting command, record store acknowledges | intent recorded, then canonical commit |
| Record store down or slow beyond a timeout | the command fails, nothing committed, retryable |
| Crash after intent, before commit | restore applies the restriction (cause event absent): safe direction |
| Crash after commit | cause event present in a later restore of a newer dump; skipped, otherwise applied |
| Old dump plus later withdrawal | replay appends `ShareStopped`; access denied after replay |
| Effect for a share created after the dump | target absent: no-op, nothing created |
| Missing, corrupt, truncated, reordered, unknown-version, stale head | gate refuses (exit code), reads stay closed |
| Replay interrupted halfway | rerun completes, no duplicate events |
| Genesis (no effects yet) | valid empty record with a genesis segment |

## Tasks & Acceptance

- [x] five batches above
- [x] the drill (record loss classes, replay, import, idempotence) and the application-level interrupted-write cases

## Implementation Notes

- Contracts fixed before the batches (names may be refined by batch 1 only with a note here):
  - `ideapot_domain::recovery`: `EffectKind` (ShareStopped, TopicMemberRemoved, MaterialWithdrawn, MaterialAccessLost, SharingAdminRevoked, DataProcessingApprovalRevoked, ScopeReduced reserved), `RecoveryEffect` (content-free), `effects_of(events) -> Vec<RecoveryEffect>`, `Segment { codec_version, installation_id, sequence, prev_digest, effects, digest }`, deterministic encode/decode, `verify_chain(&[Segment]) -> Result<Head, ChainError>` (genesis is sequence 0 with no effects), `RecordHead { sequence, digest }`.
  - `ideapot_application::ports::recovery_record::RecoveryRecordPort` (async): `append(&[RecoveryEffect]) -> Result<RecordHead, RecoveryRecordError>` (returns the head read back after the write), `head() -> Result<Option<RecordHead>, _>` (None = not initialised), `read_all() -> Result<Vec<Segment>, _>`; `RecoveryRecordError { Unavailable, Rejected, Corrupt }`; initialisation of genesis is an explicit separate call `init(installation_id)`.
  - Hook: a decorator `RecordingCommitPort<C>` around `CommitPort`: effects of the batch's events are appended and acknowledged BEFORE the inner commit; an append failure fails the commit with a retryable error and commits nothing.

## Plan Change Log

## Review Triage Log

QuickLens1318 (12 findings, all accepted, patched in one round; none deferred):

| # | Finding | Decision |
|---|---|---|
| P1-1 | `--import-record` takes record and expected head from the same backup, so nothing proves later restrictions, yet the marker was cleared | Patched: the marker stays and the restore exits 1 unless the operator passes `--accept-unproven-cutoff` (written to the state dir, shown by `status`); drill asserts both |
| P1-2 | Rollback skipped the recovery precheck, so a pre-13.18 image could accept unrecorded restrictions | Patched: rollback runs the target image's `recovery-check` before stopping anything |
| P1-3 | `DataProcessingApprovalSet` replacing a model left the old approval resurrectable | Patched: new effect kind `DataProcessingApprovalReplaced` (tag 8); replay revokes, never grants |
| P1-4 | Compose passthrough fence used a partial option parser and a denylist | Patched: while the marker exists only `compose <verb>` with the verb first and in an explicit allowlist runs |
| P1-5 | Marker check and lock ended before docker started | Patched: start verbs hold the release lock across the command |
| P1-6 | Recovery bucket could equal the attachment bucket (backed up and restored with it) | Patched: config refuses an equal normalised endpoint and bucket |
| P1-7 | Later promotions did not use the last confirmed head | Patched: `recovery_floor` in the release record (never lowered) passed as `--expected-head` by promote, rollback and backup |
| P1-8 | Startup verified only the head object | Patched: `recording_commit` verifies the whole chain |
| P1-9 | Whitespace-only endpoint counted as unconfigured | Patched: refused; empty stays unconfigured |
| P2-10 | Final restore check used the manifest head, not the replayed head | Patched: uses and confirms `GATE_HEAD` |
| P2-11 | Member-removal actor lost | Patched: header actor kept in the effect and used for the replayed event |
| P2-12 | Missing middle segment exited 12, documented 13 | Patched: `read_all` returns what exists and the chain check reports the gap |

Known limits recorded, not defects: a truncated record is detectable only against an independently known head (the manifest head or the release floor); an effect recorded for a command that then failed to commit may be applied on restore (safe direction); `recovery-resume` for a replay retry does not exist (a failed restore is redone in a fresh project); the pre-13.18 image rollback refusal now hides the migration-axis rollback refusal in `verify-pilot-ops.sh` (covered by the guard self-tests).

## Design Notes

Scout1318 (2026-12-13): the AD-2 transaction cannot include an external write; an outbox alone cannot prove that a post-dump unexported commit existed after the database is lost; no event reduces participation scope; replay must write authoritative history and projections, not only projection rows; access checks fold `ItemShared` and `ShareStopped` in ledger order and read membership projections; the daemon runs a retrying background loop.

## Verification

- fmt, clippy (workspace, wasm), unit and conformance tests (memory, PG, Turso), `cargo xtask conformance` and `verify`, the restore drill, full PG and Turso e2e.

## Auto Run Result

**Built.**
- `domain::recovery`: content-free `RecoveryEffect` (eight kinds, `ScopeReduced` reserved and never replayed), `effects_of(events)`, a canonical hand-written byte codec, `Segment` with a SHA-256 chain, `verify_chain`, `verify_chain_not_older`; golden vectors under `crates/domain/tests/golden/recovery_*.hex` (shared with epic 8's 8.7).
- `RecoveryRecordPort` and `RecordingCommitPort`: effects are appended to the external record and acknowledged (read back) BEFORE the canonical commit; a failed append fails the command and commits nothing. Wired in the server and in every CLI admin command when `IDEAPOT_RECOVERY_S3_ENDPOINT` is set; the pilot compose profile requires it.
- `S3RecoveryRecord`: create-only segment objects, read-back verified head, paginated listing, bounded calls, redacted errors; refuses the attachment bucket and a blank endpoint; startup proves the whole chain.
- `cli recovery-init | recovery-check | recovery-apply | recovery-export | recovery-import` with exit classes 10-18; replay through a dedicated application path appends same-type events with deterministic idempotency keys through the undecorated commit port (cause present: skipped; target absent or restriction already holding: no-op; nothing is ever granted or created).
- Scripts: backup records the record head and exports the record beside every backup (manifest v2); restore replays the record and clears its marker only after `recovery-check --with-db --require-applied` passes; `--import-record` keeps the marker unless `--accept-unproven-cutoff`; promote and rollback check the record against a never-lowered floor; the compose passthrough is fenced while the marker exists and holds the release lock across a start; `pilot-release.sh recovery-init`.
- Docs: `docs/pilot-operations.md` Recovery record section, exit-code table, retention and loss-of-record procedures; README.

**Verification (after the last edit):** `cargo fmt --check`; clippy for the workspace (pg and turso features) and wasm; `ideapot-web --features server --lib` 1463 passed; domain 140 + golden; application `recovery_commit` 5 and `recovery_replay` 13; adapters `recovery_s3` 12; replay scenario on Turso and on PostgreSQL (`pg_recovery_replay -- --ignored`) and memory; script self-tests (backup, release, secrets, verify-pilot-backup, verify-pilot-ops, verify-pilot); the compose recovery drill `verify-pilot-backup.sh` (restore replays the post-backup member removal on a real PostgreSQL, gate refusals 10/11/12/14/15/16, truncated and corrupted record, second apply applies 0, import-record refusal and acceptance) and `verify-pilot-ops.sh`, `verify-pilot.sh pilot-https.spec.ts`; full compose e2e: PG 333 passed; Turso 328 passed plus `attention-list` (known flake, 5 passed solo) and `sharing-defaults` (4 passed with `--no-deps`); `cargo xtask verify`.

**Not covered / residual.** A truncated record is detectable only against an independently known head (manifest head or release floor). An effect recorded for a command whose commit then failed is applied on restore (safe direction). No `recovery-resume`: a failed replay is redone in a fresh project. Restricting commands fail while the record store is down (decided). Participation-scope reduction has no event of its own; member removal is its effect and `ScopeReduced` is reserved.

