---
title: '8.30 원장에 연결한 첨부 저장소에서만 부재 증거를 받는다'
type: 'bugfix'
ticket: '30'
created: '2026-12-18'
status: 'done'
baseline_revision: '01afbb19c9b10a33eb0c00da09b83892bea62aa8'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-29-plan.md'
warnings: ['oversized']
deferred:
  - summary: >-
      The server's own removal pass (the requester's "check again" and its S-05 judgment) and the daemon still read "key absent" from the store they are configured with, not from the store the ledger is bound to.
    evidence: |-
      8.30 gates the operator CLI and the restore (`blob_identity_store_from_env` + `BoundBlobEraser` in `crates/cli`); `crates/server/src/main.rs` still builds its deleting store with `blob_eraser_from_env()`, so a server composed against a wrong or empty store would still read keys as removed and show "confirmed" to the requester. The ticket names the operator commands and the restore (the finding S2 cites `crates/cli/src/deletion.rs` and the CLI e2e), and the epic assumption allows an existing installation to run unbound until an operator binds it, which a server-side gate would break for deployments that have not bound yet. What would settle it: a decision whether the server must refuse absence evidence while unbound (a rollout order with `deletion-store bind`), then wiring `BoundBlobEraser` into the server composition and its deletion progress ports.
    location: >-
      crates/server/src/main.rs (blob_eraser_from_env), crates/daemon/src/main.rs
    severity: medium (unverified)
---

<intent-contract>

## Intent

**Problem:** The operator commands (`deletion-status`, `deletion-copy attest`, the removal pass of `admin workbench`) and the restore (`recovery-apply`, `recovery-check --with-db`) read "key absent" from whatever blob store `IDEAPOT_BLOB_*` points at. A CLI pointed at an empty directory or another installation's store therefore reads every file original of a request as removed, `attest` succeeds for both copy kinds and `complete=true` is reachable while the object still sits in the real store (finding S2).

**Approach:** Bind the ledger to one blob store explicitly. The ledger keeps one opaque store id; the store keeps the same id at a reserved location that no attachment key can name. An absence read (`Missing` of a key, `confirm_unretained`, `confirm_key_unretained`) from a store counts only when its marker equals the ledger's id; otherwise it is an unreadable store, so nothing is confirmed removed. Only an explicit operator command writes the binding; no status, statement or restore ever registers a store.

## Boundaries & Constraints

**Always:**
- The identity is an opaque UUID: the ledger side is one row, the store side one object/file named `.ideapot-store-id` at the store root (S3: the bucket root; local: the blob directory). No path, URL, bucket or prefix is the identity. An attachment key is a hyphenated UUID, so no attachment can name, list or delete the marker.
- An absence read is accepted only after reading the marker of THAT store in the same call and finding it equal to the ledger's id. A missing, different or unreadable marker, or an unbound ledger, makes the read `BlobStoreError::Storage` (never `Missing`/`Ok`), so the existing paths report `blobs-not-removed`, refuse `attest` (exit 21) and leave `recovery-apply` unconfirmed. A present object (`get` returns bytes) is truthful in any store and passes through.
- `put` and `delete` pass through unchanged (no behavior change for writes or removal attempts); only the proof of absence is gated.
- Reads never create or change a marker.
- Only `deletion-store bind [--confirm-original-store]` writes: it binds a ledger without a binding to a store without a marker and records the same fresh id on both sides (marker written first, create-only). A store that already holds objects needs `--confirm-original-store` (the operator states it is the original store). A ledger already bound never takes a different id; a store marked with another id is refused unless the ledger has no binding and the operator confirms, which adopts that id; an empty store is never bound to an already bound ledger; a bound ledger and a store without a marker that holds objects is re-marked with the ledger's id only with the confirmation flag.
- `deletion-store check` is the read-only probe of the same verdict.
- Server and daemon runtime composition are unchanged (their store stays as configured; the finding is the operator CLI and restore).

**Never:**
- No auto-registration by status, attest, register, gone, removal pass, `recovery-check`, `recovery-apply` or the restore script; no service opened by a refused restore (the incomplete-restore marker of `pilot-backup.sh` stays when `recovery-apply` fails).
- No path/URL/bucket name as identity; no marker listing or deletion through the attachment API; no change to `BlobStorePort::put/delete`, to attachment keys, or to the recovery record's installation id.
- Do not start 8.31-8.34.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Wrong store reads absent | file original in the real store; CLI pointed at an empty directory | `deletion-status`: not complete, `blobs=present`, `blobs-not-removed`; `attest backup`/`provider` exit 21; the real object remains; the empty directory gains no marker | none |
| Unbound ledger | no binding, any store | same as above (no evidence) | n/a |
| Store of another installation | store marker = other id | same refusals; marker unchanged | n/a |
| Unbound store | no marker, objects of the right keys absent | same refusals; no marker written | n/a |
| Bound and matching | `deletion-store bind` ran for the real store | removal read `Missing`/history proof accepted; `blobs=removed`; attest 0 | n/a |
| Restore, marker missing or other store | `recovery-apply`/`recovery-check --with-db --require-applied` on a restored ledger with a deletion effect | exit non-zero (unconfirmed removal / pending), ledger binding and store untouched | the restore script keeps its incomplete marker |
| Normal restart / restore with the right store | bound ledger, matching marker | unchanged behavior; removal and attest proceed | n/a |
| Bind | fresh ledger + empty store | writes both; second run is idempotent | exit 22 classes below |
| Bind refusals | marked with another id; ledger bound otherwise; empty store for a bound ledger; objects without the flag | exit 22 with a closed class, nothing written | `needs-confirmation`, `foreign-marker`, `ledger-bound`, `empty-store` |

</intent-contract>

## Code Map

- `crates/application/src/ports/blob_store.rs` -- `BlobEraserPort`; add `BlobStoreIdentityPort: BlobEraserPort` (`read_identity() -> Result<Option<Uuid>, BlobStoreError>`, `write_identity(Uuid)` create-only, `Integrity` when a marker exists, `holds_objects() -> Result<bool, _>` ignoring the marker and temporary files).
- `crates/application/src/ports/retention.rs` -- `RetentionTrackerPort`: add `blob_store_binding() -> Option<Uuid>` and `bind_blob_store(id) -> Uuid` (first binding wins and is returned again; a second different id keeps the first). Memory impl `testkit/retention_memory.rs`, PG `adapters/src/pg/topic_store.rs` (`impl RetentionTrackerPort for PgTopicStore`, l.~998), Turso `adapters/src/turso/commit.rs` (l.~875); conformance scenario `testkit/conformance/persistence/deletion_retention.rs` (transcript is compared across backends by `cargo xtask conformance`).
- Migrations: `migrations/0023_blob_store_binding.sql` (PG; `blob_store_binding(singleton BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (singleton), store_id TEXT NOT NULL)`), `migrations-turso/0012_blob_store_binding.sql` (`CREATE TABLE IF NOT EXISTS`), registered in `adapters/src/turso/mod.rs::migrate` beside `0010`. Fixtures that name the migration count: `scripts/pilot-backup.sh` fake `docker db-state` (22 -> 23 where it models the current image), `crates/adapters/tests/pg_recovery_replay.rs` only names 0022 and stays.
- `crates/application/src/services/blob_binding.rs` (new; export in `services/mod.rs` and `lib.rs`) -- `BoundBlobEraser` (wraps `Arc<dyn BlobStoreIdentityPort>` + `Option<Uuid>` ledger id; `get` verifies the marker only when the inner answer is `Missing`, `confirm_unretained` and `confirm_key_unretained` verify first, `put`/`delete` pass through), `BindingState {Bound, Unbound, Mismatch, Unreadable}` and `BoundBlobEraser::state()`, `bind_blob_store(retention, store, confirm, new_id) -> Result<Uuid, BindError>` implementing the matrix, `BindError` classes. Verification reads the marker each time (no cache).
- `crates/application/src/testkit/blob_memory.rs` -- `MemoryBlobStore` implements `BlobStoreIdentityPort` (marker kept apart from the objects).
- `crates/adapters/src/local_blob.rs` -- `LocalBlobStore` implements the identity port (`<root>/.ideapot-store-id`, written with create-new; `holds_objects` = any entry but the marker and `.*.tmp` staging files; a missing root has no objects). `crates/adapters/src/s3_blob.rs` -- `S3BlobStore` the same over the bucket root (`Path::from(".ideapot-store-id")`, `PutMode::Create`, `holds_objects` = list with a limit ignoring the marker). Marker text is the hyphenated UUID plus `\n`; anything else is `Integrity`.
- `crates/adapters/src/blob_backend.rs` -- add `blob_identity_store_from_env() -> Result<Arc<dyn BlobStoreIdentityPort>, String>` (same selection and bucket checks); `blob_eraser_from_env` keeps its signature and upcasts it, so server/daemon/seed are unchanged.
- `crates/cli/src/deletion.rs` -- `deletion-store bind|check` (new command, dispatched from `main.rs` and listed in the two `Available:` lines); `blob_store()` becomes `bound_blob_store(&Backend)`: opens the identity store, reads `backend.retention.blob_store_binding()` and returns `BoundBlobEraser` (used by `status`, `attest`; `status` must open the backend first). `removal_after_request` callers pass the bound eraser. Exit 22 for bind refusals; header comment lists it.
- `crates/cli/src/main.rs` (l.~1472 `admin_workbench`) -- the eraser that serves the commands' writes stays plain; the one passed to `removal_after_request` is the bound wrapper of it. `crates/cli/src/recovery.rs` -- `blob_eraser_for` (used by `pending_of` and `apply`) takes the opened backend and returns the bound wrapper; hint text names the binding.
- Tests: `crates/cli/tests/workbench_deletion_removal.rs` (existing process harness: Turso ledger, recovery stub, S3 stub as blob store, `file_material`; bind the real store in `file_material` so the existing 8.19/8.23 cases keep their meaning), application tests in `crates/application/tests/blob_binding.rs` (new, `MemoryBlobStore` + `MemoryRetention`), adapter marker tests (`crates/adapters/tests/local_blob_identity.rs` new; `s3_blob_store.rs` live-RustFS file keeps its gate), `crates/application/tests/deletion_completion.rs`/`recovery_deletion.rs` only where a fixture uses the CLI-level store.
- `e2e/deletion-audit-flow.spec.ts` (S2b block l.~205-225, the two-store scenario) -- bind the stack's store at the top (`deletion-store bind --confirm-original-store`, an operator step on an existing installation), then drive the empty directory, the unbound directory holding a file, and a directory marked by another id through `deletion-status` and both `attest` kinds; the real object stays; the request of C no longer reads removed through the wrong environment.
- Docs: `docs/pilot-operations.md` (connection procedure for a new and an existing installation, restore refusal action, exit 22 and `deletion-store`), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (new 8.30 section; the 8.19 "남는 것 (a)" and the line the e2e quotes at l.~984 name the old behavior), `scripts/pilot-backup.sh` hint for exit 17 only if the text claims otherwise.
- Do not change: `BlobStorePort::put/delete`, `blob_erasure.rs` flow, server and daemon composition, the recovery record codec, `local_blob` write path.

## Tasks & Acceptance

Stage rule: Stage 1 only (tests, no production change) until `## Implementation Notes` records the red run; the orchestrator runs every compiler and test. Stage 2 follows.

**Execution:**
- [ ] Stage 1: `crates/cli/tests/workbench_deletion_removal.rs` -- tests `blob_binding_*` driving the real binary (helpers `file_material`, `cli_with`, `make_record` exist there; add what is missing) against two stores: the real store (S3 stub holding the registered file) and another store. The deletion of the file material is requested through the CLI whose blob settings point at the other store; then, with the same settings, `deletion-status`, `deletion-copy attest --kind backup` and `--kind provider`, `recovery-check --with-db --require-applied` and `recovery-apply --expected-head <head of recovery-check>` are run. Expected after the fix, and the assertions to write: status exit 19 with `blobs=present` and `blobs-not-removed`; both attests exit 21; `recovery-check --require-applied` exit 16; `recovery-apply` non-zero; the real object is still readable in the S3 stub; the other store gains or changes no marker file/object. Three cases for "the other store": `blob_binding_an_empty_directory_*` (empty local directory), `blob_binding_an_unconnected_store_*` (a second local directory holding some other files and no marker), `blob_binding_another_installations_marker_*` (a local directory whose `.ideapot-store-id` holds another UUID: byte-identical afterwards). All three must fail on the unchanged code (today the empty read is accepted: `blobs=removed`, attest exit 0, check and apply exit 0); one control `blob_binding_the_real_store_*` runs the same calls against the real store and is expected green before and after except for any binding step it needs (record in Implementation Notes what each did).
- [ ] Stage 2: application + adapters + migrations + CLI as in the Code Map; application tests `blob_binding.rs` (decorator matrix, bind matrix); adapter marker tests; conformance step for the binding.
- [ ] Stage 2: process tests of the bound path (bind, status/attest/apply accept the right store, refuse unbound, foreign marker, missing marker; the binding survives a second process; refusals leave ledger and store untouched).
- [ ] Stage 2: e2e spec, docs, deferred-work.

**Acceptance Criteria:**
- Given a file original in the real store, when status or either kind of `attest` runs against an empty directory, an unconnected store or a store marked by another installation, then no absence is confirmed, no statement succeeds, the request is not complete and the original object remains; the calls create or change no marker.
- Given a restore whose ledger is unbound, or whose store lacks the marker or has another id, when `recovery-apply` runs, then it fails with the removal unconfirmed (the restore script keeps its incomplete marker), nothing is registered and no service is opened.
- Given a bound ledger and its own store, when the process restarts or a restore runs against that store, then removal, status and attest proceed as before; an operator following the docs connects an existing installation with `--confirm-original-store`.

## Implementation Notes

Stage 1 was written by a blocking child `omp -p` (read/edit/write/grep/glob, session id `7a3e0c1e-8b30-4c30-9b30-0000000b8301`; prompt `/tmp/b830/p-stage1.txt`, output `/tmp/b830/stage1.out`). The orchestrator ran `cargo fmt --all` and the red run on the unchanged production code (`RUST_LOG=warn RUST_BACKTRACE=0`, log `/tmp/b830/red-cli.log`):
- `cargo test --no-fail-fast -p ideapot-cli --test workbench_deletion_removal blob_binding` exit 101, 0 passed / 4 failed. S2 is confirmed: the three wrong-store cases (`blob_binding_an_empty_directory_confirms_no_removal`, `..._an_unconnected_store_...`, `..._another_installations_marker_...`) fail at the status assertion because the CLI pointed at the other store reports `texts=removed blobs=removed` for a request whose file still sits in the real store (so the attests, check and apply that follow would also be accepted). The control `blob_binding_the_real_store_confirms_the_removal_after_binding` fails earlier at its bind step (`unknown subcommand 'deletion-store'`): that step does not exist yet, so this one is red for a missing command, not for the defect.

Stage 2 was written by two blocking child `omp -p` runs (same tools; sessions `...0b8302` part A and `...0b8303` part B; prompts `/tmp/b830/p-stage2a.txt`, `p-stage2b.txt`). Part A: ports, `blob_binding.rs`, memory/local/S3 identity, retention port methods on memory/PG/Turso, migrations PG 0023 and Turso 0012, `blob_backend.rs`, the CLI (`deletion-store bind|check`, bound eraser in `deletion-status`, `attest`, the `admin workbench` removal pass and `recovery-*`), application matrices, conformance step, `file_material` binding. Part B: adapter marker tests, the bound-path process tests, the e2e spec, docs, deferred-work. The orchestrator ran fmt, clippy and every test; the first adapter run found one test bug (`local_marker_that_is_not_exactly_a_uuid...` used an id with no hex letters, so its "upper case" case equalled the canonical text) fixed by choosing `0xabcd_ef32`.

Decisions: the ledger half lives on `RetentionTrackerPort` (the operator's statements port: three implementations and its conformance scenario already exist, `Backend` already carries it) instead of a new port; the marker is `.ideapot-store-id` at the store root and cannot collide with an attachment key (a hyphenated UUID); `BoundBlobEraser` gates only proofs of absence (`Missing` of `get`, `confirm_unretained`, `confirm_key_unretained`), not `put`/`delete`; the server and daemon are unchanged (deferred above). The restore script has no bind step: a backup taken before the installation was connected restores an unbound ledger and `recovery-apply` refuses (exit 17) until the operator binds by hand in the isolated project (runbook). `futures-util` joined the adapters' `s3` feature for the streamed `holds_objects` listing.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 28 findings — high 0, medium 7, low 19, false 2, maybe-false 0 (the blind lens's bullet 9 is two rows; the intent lens reports no severity, its rows are graded here)
- reviewer note: four lenses ran as blocking child `omp -p` processes (read/grep/glob only, no skills, rules, context files or session), launched in one message with the prompts of the step file; diff `/tmp/b830/diff.patch` (170 kB, plan excluded), outputs `/tmp/b830/rev-*.out`.
- findings:
  - `[medium]` `[patch]` blind 1 (`bound_eraser` reads the ledger binding with `.ok().flatten()`, so a database error makes `deletion-store check` say `unbound` and tell the operator to bind): `check` now reads the binding itself and ends with exit 15 `unavailable` when the ledger cannot be read; status and attest keep the safe collapse (an unreadable binding confirms nothing either way).
  - `[low]` `[patch]` blind 2 (an existing installation silently loses every file confirmation until bound; only `recovery-apply` carried a hint): the `attest` refusal detail now names `deletion-store check`; the runbook states the upgrade step (`bind --confirm-original-store`) and that until it runs `blobs=present`. `deletion-status` stays closed-code only.
  - `[medium]` `[patch]` blind 3 (a crash between marker and ledger leaves a marker with no binding; the docs gave no way out): runbook now says to run `bind --confirm-original-store` again so the ledger adopts the marker; `foreign-marker` with the flag is the tested path (`a_store_marked_by_another_installation_is_adopted_only_on_an_unbound_ledger_with_confirmation`).
  - `[low]` `[reject]` blind 4 (local marker not fsynced, `hard_link` unsupported on some mounts): the marker uses the same temp-file + hard link publish as `put`, so it fails and recovers exactly like every attachment write on such a mount; a damaged marker is `Integrity` and the runbook says how to repair it (see edge 3). A sync call adds code for a crash window nobody showed.
  - `[low]` `[reject]` blind 5 (marker read has no size cap): the marker location is inside the store the operator already owns; whoever can plant a large object at the reserved name can also plant bytes anywhere in the store. A cap adds a second read path for no reachable harm.
  - `[false]` `[reject]` blind 6 (`holds_objects` on S3 ignores versions): `S3BlobStore::connect` refuses a bucket that is versioned, suspended or locked (`inspect_bucket`), so an S3 store that reaches `holds_objects` has no versions or delete markers.
  - `[low]` `[reject]` blind 7 (the binding row has no DB-level immutability or canonical-text check): the port keeps the first binding and every writer is the product; anyone with SQL access can also rewrite the ledger itself. The docs say "never replaced" of the product's commands.
  - `[medium]` `[patch]` blind 8 (the e2e stage assertion for C is weaker than the documented behavior): it asserts the exact line `deletion-removal: stage=removing reasons=blobs-not-removed,inventory-unattested`, which the process tests assert too (`assert_wrong_store`).
  - `[low]` `[reject]` blind 9a (S3 identity tests are `#[ignore]`): the repo's CI runs the live-RustFS file with `--ignored` (verification-gap lens confirmed `.github/workflows/ci.yml`), and the e2e compose stacks bind and check the real RustFS store.
  - `[low]` `[reject]` blind 9b (no shared conformance suite for the identity port, no concurrent first-binding test): the memory, local and S3 cases are the same few assertions; the first-binding-wins rule is the port's contract and the lost race is pinned in the application (verification-gap 1); a PG/Turso race needs a harness that nothing else in the retention port has.
  - `[low]` `[reject]` blind 10 (a backup of an unbound ledger gets no warning): the runbook states the order (bind, then back up) and what an older set needs; a warning in `pilot-backup.sh` is new behavior outside the ticket's acceptance.
  - `[low]` `[patch]` blind 11 (the 8.30 record lacks the verification state): filled from this run's commands (see Auto Run Result); the 8.19 text carries a `정정(8.30)` note instead of a contradicting claim.
  - `[false]` `[reject]` blind 12 (`blob_backend.rs` comment says the server uses `blob_eraser_from_env` "as it is" while it returns the identity-capable store): the function still returns `Arc<dyn BlobEraserPort>`, so no caller can reach the marker through it; the comment is accurate.
  - `[low]` `[reject]` edge 1 (the marker read has no size cap; a FIFO or huge object at the marker path is read whole): same as blind 5; a FIFO or object at the reserved name needs write access to the store, and the same access reaches every object in it.
  - `[medium]` `[patch]` edge 2 (a bind that wrote the marker and then failed on the ledger leaves a store a retry refuses as `foreign-marker`): same fix as blind 3 (runbook: rerun with `--confirm-original-store`, the ledger adopts the marker's id).
  - `[medium]` `[patch]` edge 3 (a malformed marker makes `bind` exit 15 with no stated way out): documented in the runbook (remove a damaged marker by hand, then bind again); the product never replaces a marker.
  - `[medium]` `[patch]` edge 4 (a database error reading the binding is reported as `unbound`): same fix as blind 1 (`check` exits 15 `unavailable`).
  - `[low]` `[reject]` edge 5 (the marker is read, then the inner absence read runs: a swap between the two is not detected): a swap needs the settings or the store to change inside one command's few milliseconds; each call re-reads the marker, and the design notes state this window.
  - `[low]` `[reject]` edge 6 (`holds_objects` ignores any `.*.tmp` dotfile): names that are neither an attachment key nor a marker are not objects of the product; treating a foreign dotfile as occupied adds a name-shape check for a store the operator filled by hand.
  - `[low]` `[reject]` edge 7 (claim: the plan says S3 `holds_objects` lists "with a limit"; the code streams and stops at the first non-marker entry): the stream ends at the first page, which is the bound the plan wanted.
  - `[low]` `[reject]` edge 8 (claim: the plan says "create-new" but the local marker publishes by hard link): the same atomic create-only publication `put` uses; the plan sentence was loose, the behavior (create-only, never replaced, never partial) is what the tests pin.
  - `[medium]` `[patch]` verification-gap 1 (the lost bind race, `LedgerBound` from `bind_ledger`, is unpinned): `a_bind_that_loses_the_race_for_the_ledger_is_refused_not_reported_as_bound` drives both arms through a retention double that answers with the winner's id.
  - `[low]` `[patch]` verification-gap 2 (the `recovery-apply` exit 17 and the hint text are asserted only as "non-zero"): `assert_wrong_store` now asserts exit 17 `replay-failed`, exit 16 `unapplied` and, for both and for the attest refusals, the `deletion-store check` hint.
  - `[low]` `[defer]` intent 1 / R-B, R-C (the server's own removal pass and the daemon are not gated): see `deferred` in the frontmatter; the ticket names the operator commands and the restore.
  - `[low]` `[reject]` intent 2 (the restore script's incomplete marker is not exercised by a diff test; the script half is carried by its existing reaction to a non-zero `recovery-apply`): the script's self-test already drives every non-zero `recovery-apply` class (11-18) to "marker stays, no service started" (`scripts/pilot-backup.sh` self-test, the `rc_class` loops); this change makes `recovery-apply` refuse with 17, which that table covers.
  - `[low]` `[reject]` intent 3 (the diff carries no recorded failing run): the red run is in `## Implementation Notes` (exit 101, 0 passed / 4 failed on the unchanged code, with the observed `blobs=removed` status).
  - `[low]` `[reject]` intent 4 (the marker is protected from attachments by the naming rule, not by a check): an attachment key is a hyphenated UUID by type (`BlobKey`), the tests assert that no key reaches the marker through `get`, `delete` or `put`.
  - `[low]` `[reject]` intent 5 (the confirm flag is the operator's statement, a copied marker passes): by design, per the epic assumption ("기존 설치는 원 저장소임을 운영자가 확인한 뒤 연결한다"); the runbook says so.

## Design Notes

The marker lives with the bytes it vouches for: copying the bucket with the objects (the backup script's `rclone copy`) carries it, a store swapped for an empty one loses it. The ledger half lives in the database (included in a dump) so a restore of a backup taken after binding brings both halves; a backup taken before binding restores an unbound ledger and `recovery-apply` refuses until the operator binds with the confirmation. Absence evidence is gated, not writes: an object that is present is present in any store.

## Auto Run Result

**Status:** done. **Follow-up review recommended:** true — the patched `deletion-store check` path for an unreadable ledger (exit 15) has no test (it needs a retention port that fails on read), and the interrupted-bind recovery (`bind --confirm-original-store` adopting an orphaned marker) is documented and covered only by the adopt-a-foreign-marker case, not by an interrupted bind. Patched entries by verdict: medium 5 entries (7 rows), low 2.

**Summary.** The ledger is bound to one blob store through an opaque UUID kept in `blob_store_binding` (PG 0023, Turso 0012) and in `.ideapot-store-id` at the store root. `BoundBlobEraser` lets a proof of absence (a key reading `Missing`, `confirm_unretained`, `confirm_key_unretained`) through only after reading the marker of the same store and finding it equal to the ledger's id; otherwise the read is a `Storage` error, so the removal is unconfirmed (`blobs=present`, `blobs-not-removed`, `attest` exit 21, `recovery-check --require-applied` 16, `recovery-apply` 17). It wraps the store in `deletion-status`, `deletion-copy attest`, the `admin workbench` removal pass and the `recovery-*` commands. `deletion-store bind [--confirm-original-store]` is the only writer; `deletion-store check` is its read-only probe (exit 22 for refusals). Runbook, deferred-work and the e2e two-store scenario are updated.

**Findings.** S2 confirmed and fixed. Red run on the unchanged code: the three wrong-store process tests failed at `blobs=removed` (see Implementation Notes). Not refuted.

**Files changed.**
- `migrations/0023_blob_store_binding.sql`, `migrations-turso/0012_blob_store_binding.sql`, `crates/adapters/src/turso/mod.rs` -- the ledger's one-row binding.
- `crates/application/src/ports/{blob_store,retention,mod}.rs`, `src/lib.rs`, `src/services/{blob_binding,mod}.rs`, `src/testkit/{blob_memory,retention_memory}.rs`, `src/testkit/conformance/persistence/deletion_retention.rs` -- identity port, retention methods, decorator, bind logic, conformance step.
- `crates/adapters/src/{local_blob,s3_blob,blob_backend}.rs`, `src/pg/topic_store.rs`, `src/turso/commit.rs`, `Cargo.toml` -- marker on local and S3, binding on PG and Turso.
- `crates/cli/src/{deletion,recovery,main}.rs` -- bound eraser wiring, `deletion-store`.
- Tests: `crates/application/tests/blob_binding.rs`, `crates/adapters/tests/{local_blob_identity,s3_blob_store}.rs`, `crates/cli/tests/workbench_deletion_removal.rs`, `e2e/deletion-audit-flow.spec.ts`.
- `docs/pilot-operations.md`, `_bmad-output/.../deferred-work.md`, `scripts/pilot-backup.sh` (self-test fixtures model migration level 23).

**Review.** Four lenses (blind, edge-case, verification-gap, intent-alignment), 28 findings: patches applied 7 entries (blind 1/edge 4: `check` reads the binding and exits 15 on a read error; blind 2: attest refusal names `deletion-store check`; blind 3/edge 2 and edge 3: runbook for an interrupted bind and a damaged marker; blind 8: exact stage line in the e2e; verification-gap 1: lost-race test; verification-gap 2: exit 17, exit 16 and hint asserted; blind 11: verification record), 1 deferred (the server's and daemon's own removal pass still read the store they are configured with, medium unverified), rejected with reasons: blind 4, 5, 6, 7, 9a, 9b, 10, 12, edge 1, 5, 6, 7, 8, intent 2-5 (each row in the log above).

**Verification** (orchestrator, `RUST_LOG=warn RUST_BACKTRACE=0`, `CARGO_TARGET_DIR` inherited; logs in `/tmp/b830`):
- red: `cargo test --no-fail-fast -p ideapot-cli --test workbench_deletion_removal blob_binding` on the unchanged code: exit 101, 0 passed / 4 failed.
- `cargo fmt --all --check` exit 0. `cargo clippy --workspace --all-targets -- -D warnings` exit 0.
- `cargo test --no-fail-fast -p ideapot-cli` exit 0 (workbench_deletion_removal 22 passed, 16 of them `blob_binding_*`; the other CLI targets pass). `cargo test --no-fail-fast -p ideapot-application` exit 0, 1935 passed, 0 failed (includes `blob_binding` 15 and the retention conformance step on memory).
- `cargo test -p ideapot-adapters --features local_fs --test local_blob_identity` exit 0 (4 passed); `--features local_fs,turso --test local_blob_identity --test turso_persistence_conformance` ran the Turso conformance, 17 passed (exit 0 after the marker-test fix); `--features pg --test pg_persistence_conformance retention_tracking -- --ignored` exit 0 (1 passed, real PostgreSQL 18 container incl. migration 0023); `--features pg --test pg_recovery_replay -- --ignored` exit 0 (5 passed); `cargo xtask conformance` exit 0 (all 3 backends passed; normalized transcripts identical).
- `scripts/pilot-backup.sh --self-test` exit 0.
- e2e, once per backend on a run-owned compose stack (one stack at a time, torn down by `verify-browser.sh`; `COMPOSE_ENV_FILES=/tmp/b830/e2e.env`, a copy of `.env.example` with random secrets incl. `TRACER_SCOPE_ADMIN_PASSWORD`; `.env` untouched): `scripts/verify-browser.sh . /tmp/b830/evidence pg --project=existing deletion-audit-flow.spec.ts` exit 0, 2 passed, 379 s including the image build (the build log shows a non-fatal `wasm-opt` SIGABRT message of the dioxus tool; the stack built and ran), and the same for `turso` exit 0, 2 passed, 26 s; the script ran `check:helpers` and `typecheck` first.
- `cargo xtask verify` exit 0 (see the final run recorded in the commit).
- Not run: the live-RustFS marker cases in `s3_blob_store.rs` (`#[ignore]`, CI runs them with `--ignored`); the compose stacks bound and checked the real RustFS store through `deletion-store`.

**Residual risk.** The server and daemon keep their configured store (deferred). A restore of a backup taken before the installation was connected cannot be finished through `pilot-backup.sh` (no bind step); the runbook gives the manual proof in the isolated project and the script's marker stays. The product cannot verify the operator's `--confirm-original-store` statement; a copied marker passes. The marker is re-read per call, so a store swapped inside one command's window is not detected.

## Verification

**Commands:**
- `cargo test -p ideapot-cli --test workbench_deletion_removal blob_binding` -- expected: pass (count recorded)
- `cargo test -p ideapot-application --test blob_binding` -- expected: pass
- `cargo xtask verify` -- expected: exit 0
