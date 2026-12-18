---
title: '8.23 Two process tests tell "removing" from "stage unreadable" on the operator CLI'
type: 'chore'
ticket: '23'
created: '2026-12-18'
status: 'done'
baseline_revision: '9ae65e41e33ce22069a09fc84b548d5421ba16b0'
route: 'full'
route_source: 'auto'
risk: 'low'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter','edge-case-hunter','verification-gap','intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/epic-audit-and-deletion.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-cli-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** `ideapot-cli admin workbench` prints one `deletion-removal: stage=...` line on stderr after it commits a `RequestMaterialDeletion` (8.19). The `removing` stage (file key not confirmed removed) and `stage=unreadable` (the stage could not be read) are covered only by unit tests of `removal_line` and `bounded_outcome` and by the compose e2e; no process test shows that the operator can tell them apart, that the exit status stays 0, that stdout stays one JSON value and that the request stays in the ledger.

**Approach:** Add two process tests in `crates/cli/tests/workbench_deletion_removal.rs` over a file material whose attachment lives in a loopback S3 blob stub (the process runs with `IDEAPOT_BLOB_BACKEND=s3`). One makes the stub refuse the key's removal (HTTP 500, the key stays readable) and expects `stage=removing` with `blobs-not-removed`. The other makes the stub withhold the response to the key's removal, so the pass outlives the shared `REMOVAL_PASS_LIMIT` (20 s), and expects the single line `deletion-removal: stage=unreadable`. No product code changes.

## Boundaries & Constraints

**Always:**

- Production behavior and the 20 s `REMOVAL_PASS_LIMIT` stay as they are: no flag, environment variable, shorter limit or other seam in a product crate. The `unreadable` test waits out the real limit; its S3 client timeout (30 s) is longer than the limit, so the outer bound is what ends the pass.
- The `removing` evidence is a key that stays readable in the store the request process sees: the stub answers the key's `DELETE` with a server error and keeps the object. Pointing the process at an empty blob directory is not evidence (the process would then find the key absent and report `remaining`).
- Each test asserts, on one process run of the request: exit code 0; stdout is exactly one line that parses as `WorkbenchResultWire` with the material's `target_id`; the stderr lines starting with `deletion-removal:` are exactly the one expected line (no id or label in it); the request event stands in the ledger (`MaterialDeletionRequested` on the material's stream); and a follow-up `deletion-status` (own process, same environment, stub back to normal answers) exits 19 with `complete=false` and `blobs=present`.
- `removing` line: `deletion-removal: stage=removing reasons=` whose reason list contains `blobs-not-removed` and, in the closed order, any other open reason (the judgment runs after the text removal, so `texts-not-removed` is absent).
- `unreadable` line: exactly `deletion-removal: stage=unreadable` (nothing after it).
- The shared loopback S3 stub (`crates/cli/tests/support/mod.rs`) gains what a second, blob-store instance needs and nothing else: a bucket name chosen at start (default stays the recovery bucket), `?versioning` answered with an empty `VersioningConfiguration`, `?object-lock` answered `404 ObjectLockConfigurationNotFoundError`, `?versions` answered with an empty complete `ListVersionsResult`, `DELETE` of an object, and a test-controlled behavior for `DELETE`: `Normal` (remove, 204), `Refuse` (500 `InternalError`, object kept), `Hang` (no response until the stub is dropped). The recovery tests keep working unchanged.
- File material is set up without a server: the test writes the object into the blob stub, reserves the key for the owner in the ledger (`ContentStorePort::reserve_attachment` on `TursoCommit`, `ReservationState::Reserved`, unexpired, the owner's account id from the seed output, no target material), then registers the material through `admin workbench` with `RegisterMaterial { filename: "original.pdf", attachment: {blob, media_type: "application/pdf"}, .. }`. The bytes begin with `%PDF-` and the rest need not be a readable PDF.

**Never:** changing any product source, `Cargo.toml` or the `deletion-removal` contract; a sleep-based wait other than the real 20 s limit; skipping a test when the environment differs; asserting stderr text beyond the closed line (no ids, no store message); a test that only passes because the process exits early.

## I/O & Edge-Case Matrix

| Scenario | State | Output / effect |
|---|---|---|
| Removal refused by the store | file material, `DELETE` of its key answers 500 and the key stays | exit 0, one JSON value on stdout, stderr `stage=removing reasons=blobs-not-removed,...`, request stands, `deletion-status` exit 19 `blobs=present` |
| Removal never answers | file material, `DELETE` never answered | after the 20 s limit: exit 0, same JSON, stderr exactly `deletion-removal: stage=unreadable`, request stands, `deletion-status` exit 19 |

</intent-contract>

## Code Map

Baseline `9ae65e4`.

- `crates/cli/tests/workbench_deletion_removal.rs` -- existing process tests (8.19) with helpers `Sandbox`, `cli`, `seed`, `command_file`, `workbench`, `material_state`, `removal_lines`, constants `OWNER_HANDLE`, `REMOVAL_LINE`. Add the two tests and the helpers they need; keep the existing tests passing. Update the file's module comment, which says the `removing` stage is not driven by a process test.
- `crates/cli/tests/support/mod.rs` -- loopback S3 stub (`Stub`, `answer`, `serve`, `make_record`, `recovery_env`). Shared with `recovery_unproven.rs`, which must keep compiling and passing unchanged. Extend as the contract says. The accept loop spawns one thread per connection, so a `Hang` connection can sleep, polling the stop flag, without blocking others; `Drop` sets the flag.
- `crates/adapters/src/s3_blob.rs` -- read only: `S3BlobStore::from_env` runs `inspect_bucket` (`GET /<bucket>?versioning`, `GET /<bucket>?object-lock`), objects use path style `/<bucket>/<key>`, `confirm_key_unretained` lists `GET /<bucket>?versions&prefix=<key>&max-keys=..` and needs `<ListVersionsResult>` with `<IsTruncated>false</IsTruncated>`. Environment: `IDEAPOT_BLOB_BACKEND=s3`, `IDEAPOT_S3_ENDPOINT`, `IDEAPOT_S3_BUCKET`, `IDEAPOT_S3_ACCESS_KEY_ID`, `IDEAPOT_S3_SECRET_ACCESS_KEY`, `IDEAPOT_S3_ALLOW_HTTP=true` (constants in `ideapot_adapters::s3_blob`, `blob_backend::BLOB_BACKEND_ENV`). The recovery record may not share endpoint and bucket with the blob store, so the blob stub is a second `Stub` instance.
- `crates/cli/src/deletion.rs`, `crates/cli/src/main.rs` (`admin_workbench`) -- read only: the line, `bounded_outcome`, `REMOVAL_PASS_LIMIT`; a removal that fails leaves the part unconfirmed (application `remove` swallows store failures), a pass longer than the limit is `None`.
- `crates/application/src/services/workbench.rs` `RegisterMaterial` (~l.3100): an attachment needs a filename ending in an original kind (`.pdf`), `verified_original` (media type `application/pdf`, `%PDF-` signature, size within the input budget, bytes read through the blob store and matching `BlobRef`), and `active_reservation` (reserved, unexpired, same principal and topic).
- `crates/kernel/src/blob.rs` `BlobRef::of(BlobKey(uuid), &bytes)`; `ideapot_wire::workbench::MaterialAttachmentWire { blob, media_type }`; `AttachmentReservation` in `crates/application/src/ports/persistence.rs`.
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- the 8.19 section lists the residual that the `removing` and `unreadable` stages are not driven through the process; mark it resolved in place (cite 8.23).
- Do not touch: product crates, `recovery_unproven.rs` behavior, `e2e/`, docs.

## Tasks & Acceptance

**The implementation agent only edits files (CONVENTIONS `Delegated edits`): no cargo, compiler, formatter, test or compose run.**

**Execution:**
- [ ] `crates/cli/tests/support/mod.rs` -- bucket choice, blob-store routes, delete behavior control.
- [ ] `crates/cli/tests/workbench_deletion_removal.rs` -- the file-material fixture and the two tests; module comment.
- [ ] `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- mark the 8.19 residual resolved.

**Acceptance Criteria:**

- Given a file material whose key the blob store refuses to remove, when the operator requests its deletion, then the command exits 0 with the unchanged one-line JSON, stderr has one `deletion-removal: stage=removing reasons=...blobs-not-removed...` line, the request stands in the ledger and `deletion-status` says incomplete with `blobs=present`.
- Given a blob store that never answers the removal, when the operator requests the deletion, then after the shared limit the command exits 0 with the same JSON, stderr has exactly `deletion-removal: stage=unreadable`, and the request stands and is incomplete.
- Given the stage mapping is changed (removing printed as another stage, unreadable printed as a stage) or a failed removal is propagated as a command failure, then the matching test fails.

## Implementation Notes

- The implementation ran as an edit-only `omp -p` child (read, edit, write, grep, glob); the main session ran every compiler, formatter and test (`RUST_LOG=warn`, inherited `CARGO_TARGET_DIR`, logs under `/tmp/b823`).
- Production code is untouched and `REMOVAL_PASS_LIMIT` stays 20 s: no test seam was possible without a product flag, so the `unreadable` test waits out the real limit (about 22 s) and asserts the run lasted at least the limit.
- The stub's removal answer is applied to the multi-object delete (`POST /<bucket>?delete`) that `object_store` 0.14 uses for `ObjectStore::delete`; the child had only wired a plain `DELETE /<key>`, which the process never sends, so the first run showed `removing` for both tests (a 501 on the POST). The fix answers the POST (and the single `DELETE`) through one `deleted` helper.
- `Refuse` answers 500 to the bulk request (the client retries twice, the key stays readable); `Hang` reads the request and never answers.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 15 findings (blind 10, edge 5, gap 0) — high 0, medium 1, low 10, false 4, maybe-false 0 (intent-alignment lens: descriptive, not counted; its divergences are in the last row)
- findings:
  - `[medium]` `[patch]` No control showed the `removing` result comes from the refused removal and not from a broken stub (the first run had shown `removing` for both tests because the stub answered 501 to the bulk delete) (blind) — added `a_removal_the_store_carries_out_is_remaining_and_the_key_is_gone`: the same fixture against a stub that removes the key is `stage=remaining` with `texts=removed` and `blobs=removed`.
  - `[low]` `[patch]` The `unreadable` test had no upper bound, so a pass that ended on the blob store's own 30 s timeout would also pass (blind) — asserted `elapsed < REMOVAL_PASS_LIMIT + 8 s`; mutation with a 300 s limit now fails it (30.35 s).
  - `[low]` `[patch]` The `removing` assertion only required `blobs-not-removed` in the list and copied the reason order into the test (blind) — the line is pinned exactly (`stage=removing reasons=blobs-not-removed,inventory-unattested`, deterministic with the record configured) and `REASON_ORDER` is gone.
  - `[low]` `[patch]` Nothing showed the text part was removed before the blob stage (blind) — `check_request_stands` also asserts `texts=removed` in `deletion-status`.
  - `[low]` `[patch]` `check_request_stands` reset the stub without saying so (blind) — the reset moved into the named helper `status_after` and the doc comments state it.
  - `[low]` `[patch]` `deferred-work.md` still said the 8.19 process tests cover text material only and cited a missing 8.23 section (blind) — the 8.19 residual (c) and verification lines are rewritten and a short 8.23 section is added.
  - `[false]` `[reject]` The plan is unfinished: empty logs, no results (blind) — it was read mid-review; this log and the result below are the record.
  - `[low]` `[reject]` The single `DELETE /<key>` branch is untested dead surface (blind) — three lines through the shared `deleted` helper and the S3 API's own removal call; the process never sends it, and the stub states it is the fallback.
  - `[low]` `[reject]` The bulk-delete parser does not unescape XML (blind) — keys are UUIDs, which have no escapable characters.
  - `[false]` `[reject]` Detached `Hang` threads leak across tests (blind) — they poll the stop flag and end when the `Stub` drops at the end of the test.
  - `[low]` `[reject]` Escaped keys or a body without `<Key>` make the stub report success without removing (edge) — same UUID-key argument; a stub that did not remove would fail the control test.
  - `[low]` `[reject]` A hung request keeps hanging after `set_delete(Normal)` (edge) — the behavior is switched only after the request process exited.
  - `[false]` `[reject]` Refuse retries could approach the 20 s limit and turn the line into `unreadable` (edge) — the stub answers 500 at once; the run took about 0.6 s.
  - `[low]` `[patch]` Upper bound on the `unreadable` run (edge) — same patch as the second row.
  - `[false]` `[reject]` `material_state` may panic on `commit.get` for an empty body of a file material (edge) — both tests and the control call it for the file material and pass.
- Intent-alignment lens: descriptive. R1 (process tests only, no product change) with the mutation clause as acceptance (R3) is implemented; R2 (a test-only time shortening) is unavailable without a product flag and not used; the tests exercise the intended surface (the binary's stderr, exit code, stdout, the Turso ledger). It noted the file registration reserves the key in the ledger directly (no server in a CLI process test), that the stub grew beyond the absence check because `S3BlobStore` needs its bucket checks, and that the post-run `deletion-status` reads state after the stub recovers; the mutation results are recorded here and in `deferred-work.md`.

## Auto Run Result

**Done.**
- **Scope:** two process tests over a file material whose attachment is in a loopback S3 blob stub: `a_removal_the_store_refuses_is_named_removing_and_the_request_stands` (stderr exactly `deletion-removal: stage=removing reasons=blobs-not-removed,inventory-unattested`) and `a_removal_that_never_answers_is_unreadable_after_the_limit` (stderr exactly `deletion-removal: stage=unreadable`, run time between the 20 s `REMOVAL_PASS_LIMIT` and 28 s). Both assert exit 0, one JSON value on stdout, no id in the line, the request in the ledger and `deletion-status` 19 with `texts=removed`, `blobs=present`. A control test shows the same request against a store that removes the key is `stage=remaining` with `blobs=removed`. No product code and no limit changed (no test-only seam exists without a product flag; the test waits out the real 20 s).
- **Files changed:** `crates/cli/tests/support/mod.rs` (bucket choice, bucket checks, bulk and single delete, `DeleteBehavior`), `crates/cli/tests/workbench_deletion_removal.rs` (fixture, helpers, three tests, module comment), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (8.19 residual resolved, 8.23 section), this plan.
- **Review breakdown:** patches 7 rows (1 medium, 6 low incl. the duplicate bound row; none high), deferred 0, rejected 8 rows (4 false, 4 low) with reasons in the log.
- **Follow-up review recommended:** false. One medium patch, no high; every patched path was re-run.
- **Verification (`RUST_LOG=warn`, logs under `/tmp/b823`):** `cargo fmt --all --check` exit 0; `cargo clippy -p ideapot-cli --all-targets -- -D warnings` exit 0; `cargo test -p ideapot-cli --test workbench_deletion_removal --test recovery_unproven` exit 0 (6 and 2 passed, 22.5 s); `cargo xtask verify` exit 0 (ALL GUARDS PASSED). Mutations (each reverted with `git checkout`): `Removing` code printed as `remaining` fails the removing test; the unreadable line replaced by a guessed `removing` stage fails the unreadable test; propagating a removing/unreadable outcome as a command error fails both tests; a 300 s pass limit fails the unreadable test's upper bound (30.35 s).
- **Residual risks:** the `unreadable` test takes about 22 s of wall time; it depends on the S3 client's 30 s request timeout being longer than the shared limit (a shorter client timeout would still end `unreadable` or `removing`, and the lower bound would then fail loudly); the gate-failure source of `unreadable` still has only the unit test (a removed member's replay is refused first).

## Verification

Logs under a run-owned directory, `RUST_LOG=warn`, inherited `CARGO_TARGET_DIR`, original exit codes kept.

**Commands:**
- `cargo fmt --all --check`; `cargo clippy -p ideapot-cli --all-targets -- -D warnings`.
- `cargo test -p ideapot-cli --test workbench_deletion_removal --test recovery_unproven`.
- `cargo xtask verify`.
- Mutation: change the `Removing` stage code, change the `unreadable` line, propagate a removal outcome as a command error: each new test must fail on its own.
