---
title: '8.17 삭제 요청과 겹친 개정 업로드와 connector 쓰기를 차단한다'
type: 'feature'
ticket: '17'
created: '2026-12-18'
status: 'done'
baseline_revision: '9a64b69f990c63f76e7cff953b463566f1008df9'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/epic-audit-and-deletion.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-blob-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-key-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** A file revision is uploaded in two steps: the bytes go to the blob store under a reserved key (`attachment_reservation`, bound to a principal and topic only), and a later revision command commits the reference. A deletion request that lands in between never names that key: the removal list is derived from the ledger, so the reserved bytes stay until the reservation expires and the daemon deletes them without any proof (and a write still in flight can land after that delete). Connector adoption and import-again read the material first and write a new body later; nothing in the tests shows a request in between leaves no new body.

**Approach:** The upload names the material it is a revision of; the reservation records that target. The commit that records a deletion request moves the target's still-`Reserved` rows to `Reclaiming` in the same transaction, so a later revision commit is refused and cleanup no longer treats them as usable. The removal list also names every uncommitted reservation of the material: the erase pass deletes each key, proves it absent with the 8.16 key proof, and only counts it removed once the reservation's expiry has passed (no upload can still be writing). Application and conformance tests prove the refusal and the other attachment's survival; overlap tests prove adoption and import-again end in `Conflict` with no recorded body.

## Boundaries & Constraints

**Always:**

- A reservation is linked only through an explicit `target_material_id` given at upload time; an upload without one keeps today's behaviour. Never infer a target from the principal or the topic, and never touch a reservation of another material, a committed one (its key is in the ledger) or an untargeted one.
- The flip (`reserved` -> `reclaiming` for the request's material) happens inside the commit transaction of the batch holding `MaterialDeletionRequested`, on all three backends, and is mutually exclusive with the commit transition and the cleanup claim (conditional updates). A reservation of a target that does not equal the attachment write's material is a `Conflict` at commit.
- The removal list gains the target's non-committed reservations (`reserved`, `reclaiming`, `reclaimed`). `erase_blobs` deletes each key, reads it as `Missing`, applies `confirm_key_unretained`, and `confirm_unretained` stays once per pass. A key whose reservation has not expired (`expires_at_micros > now`) is never `Removed`: a late write may still land, so it is `Unconfirmed(RetentionUnverified)` (existing reason; no new variant, wire field or exit code) even if the key reads absent. Reading alone (`blobs_read_removed`, so `restore_apply`, `count_unerased`, `assess`) applies the same rule.
- Reading the reservations is a read of `ContentEraserPort`; a read failure fails the trace like other store failures (never "no uploads").
- Connector adoption and import-again keep their stream-version fences: a request committed between their read and their commit ends in `Conflict` and the batch's content bodies are not stored.

**Never:** delete another upload because the same person and topic uploaded it; treat a reservation as a ledger-committed revision; wait for expiry as the only mechanism; add a ledger event, field, golden or wire shape beyond the optional query parameter of the upload route; change `RemovalTargets::trace` inputs; change deletion permission rules; change the ContentStorePort trait (only `ContentEraserPort` grows); delete versions or markers in the blob store.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Request after a revision upload | reservation R1 (target M, `reserved`), R2 (target N), R3 (no target); request for M | R1 -> `reclaiming`; revision commit with R1 is `Conflict`; R2 and R3 commit normally | `Conflict` |
| Wrong target | R1 targets M; commit attaches it to N | `Conflict`, nothing written | `Conflict` |
| Erase pass, upload unexpired | R1 target M, bytes stored, now < expiry | key deleted and proven absent, state `Unconfirmed(RetentionUnverified)` | closed reason |
| Erase pass, upload expired | same, now >= expiry | `Removed` after delete + `Missing` + key proof + bucket check | `StillStored` if a version remains |
| Reclaimed before the request | R1 `reclaimed`, target M | key still proven absent (bytes may have been put after the old delete) | same reasons |
| Adoption/import-again overlap | request commits after the read, before the commit | `Conflict`, no body of the batch readable | `Conflict` |
| Upload for revision | `?filename=..&material=<uuid>` | reservation records the target; malformed id is refused | 404/422 |

</intent-contract>

## Code Map

Baseline = HEAD at creation. Mechanisms: `story-blob-plan.md` (8.6 pass), `story-key-plan.md` (8.16 key proof).

- `crates/application/src/ports/persistence.rs` -- `AttachmentReservation` gains `target_material_id: Option<Uuid>` (doc: the material a revision upload is for; `None` for registration uploads and API uploads that name none). `ContentEraserPort` gains required `async fn reserved_uploads(&self, material_id: Uuid) -> Result<Vec<AttachmentReservation>, PortError>`: every reservation whose target is `material_id` and whose state is not `Committed`. Update the `reservation_judged_at_micros`/`ReservationState` docs for the flip and the target match.
- `crates/application/src/services/attachments.rs` -- `StoreAttachmentRequest.target_material_id: Option<Uuid>` into the reservation. Callers: `crates/server/src/attachments.rs`, `testkit/conformance/attachment_lifecycle.rs`.
- `crates/application/src/testkit/commit_memory.rs` -- memory: reserve stores the target; commit rejects a target mismatch; a batch holding `MaterialDeletionRequested(e)` flips `Reserved` rows with `target == e.material_id` to `Reclaiming` (staged with the batch, applied only on success); `reserved_uploads` (also on the `ContentEraserPort` impl).
- `crates/adapters/src/pg/topic_store.rs` -- new migration `migrations/0022_reservation_target.sql` (`ALTER TABLE attachment_reservation ADD COLUMN target_material_id TEXT` + partial index on it); `reserve_attachment` binds it; the commit `UPDATE ... SET state='committed'` adds `AND (target_material_id IS NULL OR target_material_id = $5)`; inside the commit transaction, for each `MaterialDeletionRequested` event, `UPDATE attachment_reservation SET state='reclaiming' WHERE target_material_id=$1 AND state='reserved'`; `reservation_row` reads it; `reserved_uploads`. Register the migration where PG migrations are listed (`pg/migrate.rs`).
- `crates/adapters/src/turso/commit.rs`, `turso/mod.rs`, `migrations-turso/0011_reservation_target.sql` -- same for Turso (IMMEDIATE transaction; the existing `SELECT 1 ... state='reserved' ...` guard gains the target condition).
- `crates/application/src/services/deletion_targets.rs` -- `RemovalTargets` carries `uploads: Vec<ReservedUpload>` (`key: BlobKey`, `write_ended: bool`); `pub async fn with_reserved_uploads(self, content: &dyn ContentEraserPort, now_micros: i64) -> Result<Self, PortError>` (write_ended = `expires_at_micros <= now`); `uploads()`; `holds_blobs()` (any target blob or any upload). Not part of `trace`.
- `crates/application/src/services/blob_erasure.rs` -- `BlobErasureReport` gains `uploads: Vec<UploadErasure { key, state: BlobState }>`; `blobs_removed()` covers both; `unconfirmed()` still lists blob entries (keep its callers working; add `unconfirmed_uploads()`); `erase_blobs` runs delete -> `confirm_removed` (probe `BlobRef::of(key, &[])`: any non-`Missing` read is `StillStored`/`Unreadable`) -> `RetentionUnverified` when `!write_ended`; uploads that read absent join the bucket check's `absent` set. A shared private helper keeps one implementation of the key sequence.
- `crates/application/src/recovery_erasure.rs` -- `trace()` adds `.with_reserved_uploads(ports.text, ports.replay.clock.now_micros())`; `erase_restored`'s "no blob" shortcut and `blobs_read_removed` use `holds_blobs()`/`uploads()` (uploads not `write_ended` -> `false`).
- `crates/application/src/services/deletion_completion.rs` (`targets_of`) and `deletion_progress.rs` (`remove`) -- same `with_reserved_uploads` call (`erasure.replay.clock`), `remove` runs `erase_blobs` when `holds_blobs()`.
- `crates/server/src/attachments.rs` -- optional `material` query (`Uuid`, malformed -> 422 with a plain reason) -> `target_material_id`.
- `crates/web/src/upload.rs`, `form.rs` (`PendingUpload`), `material_forms.rs` (the revision draft's `upload()` supplies its material id; registration `None`) -- the browser posts `&material=<id>` for a revision. Extract the URL building into a pure function with a unit test.
- Every `AttachmentReservation { .. }` constructor and every `ContentEraserPort` impl: `crates/adapters/src/{pg,turso}`, `application/src/testkit/conformance/{attachment_lifecycle.rs,persistence.rs,persistence/material_deletion/erasure.rs}`, `application/tests/{online_material,workbench,deletion_progress,recovery_deletion}.rs`.
- Tests (see Tasks). Docs: `docs/pilot-operations.md` (blobs-not-removed row and the removal paragraph), `deferred-work.md` (resolve the 8.12 line "revision upload reserved before the request", add `## 8.17`).
- Do not touch: `crates/wire`, `crates/domain`, the ledger codec/goldens, `ContentStorePort`, `claim_expired_reservations`/`reclaim_expired` semantics, e2e fixtures beyond the one assertion named below.

## Tasks & Acceptance

**Implementation agents edit files only (CONVENTIONS `Delegated edits`): no cargo, compiler, formatter or test runs. No one-off scripts that edit files (use the edit tool).**

**Execution:**
- [x] port, memory commit, PG + Turso (migrations, reserve, commit, flip, `reserved_uploads`), `attachments.rs`, every constructor and stub -- the link, the flip and the list
- [x] `deletion_targets.rs`, `blob_erasure.rs`, `recovery_erasure.rs`, `deletion_completion.rs`, `deletion_progress.rs` -- uploads in the removal list, key proof, write-ended rule
- [x] server route, web client, form -- the revision upload names its material
- [x] conformance (`attachment_lifecycle.rs`, `material_deletion.rs`): link round trip, flip at request, revision commit `Conflict`, target mismatch `Conflict`, control reservations (other target, untargeted) stay `Reserved` and commit, `reserved_uploads` content; runs on memory, Turso and PG
- [x] application tests: `deletion_blobs.rs` (uploads removed/unconfirmed/StillStored/late write/DeleteFailed), `deletion_completion.rs`/`recovery_deletion.rs` (reading refuses an unexpired or retained upload), connector overlap tests (adoption, import-again, refresh observation if the harness allows) with a content-write spy
- [x] live ignored RustFS tests in `crates/adapters/tests/s3_blob_store.rs`; server test for the `material` query; one `e2e/attachments.spec.ts` assertion that the revision upload request carries `material=`
- [x] `docs/pilot-operations.md`, `deferred-work.md`

**Acceptance Criteria:**

- **AC1 (refused commit):** Given a revision upload reserved for material M and an unrelated reservation, when a deletion request for M commits, then the revision commit with M's key is `Conflict` on memory, Turso and PG, the other attachment still commits, and removing the flip makes the test fail.
- **AC2 (bytes proven absent):** Given M's reserved key with stored bytes, when the pass runs after the reservation expired, then the key is deleted, `Missing`, key-proven and `Removed`; before expiry it is `Unconfirmed(RetentionUnverified)`; a version left under the key is `StillStored` (live RustFS positive control); `blobs_read_removed`/`restore_apply`/`assess` refuse in the same cases.
- **AC3 (overlap, connector):** Given a request committing after adoption's or import-again's read, when the command commits, then it ends `Conflict` and none of the batch's bodies is readable; removing the material-stream fence makes each test fail.
- **AC4 (no collateral):** Given another person's or another material's or an untargeted upload in the same topic, when M's request runs, then those reservations and bytes are untouched.

## Implementation Notes

One edit-only agent (`omp -p`, blocking, read/edit/write/grep/glob tools) implemented the plan; nothing it wrote was compiled by it. The orchestrator ran every compiler, formatter and test (logs under `/tmp/b817`, `RUST_LOG=warn`, inherited `CARGO_TARGET_DIR`). Facts:

- Product: `AttachmentReservation.target_material_id` (PG 0022, Turso 0011 applied once by a column check in `turso/mod.rs`); `ContentEraserPort::reserved_uploads`; the flip and the target match in the memory, PG and Turso commit; `RemovalTargets::with_reserved_uploads` (+ `uploads()`, `holds_blobs()`, registrant filter); `erase_blobs` reports `UploadErasure`; `upload_read_removed` for the reading paths; the upload route's optional `material` query and the revision form's `upload_url`.
- The connector overlap tests commit a raw deletion request on the material stream between the command's read and its commit (the harness's `Recording` store) and drop the batch's topic guard so only the stream fence can refuse; adoption and import-again each end `Conflict` with no readable body. No production connector code changed: the stream-version fence already refused them.
- Triage patches applied by the orchestrator (the implementation child is not resumable under `--no-session`): registrant filter, text-first removal order, the `deletion_progress.rs` upload test, the conformance cleanup-after-request assertion, docs and deferred-work lines.
- Compose e2e used a run-owned env file (`/tmp/b817/run.env`, copied from the previous run-owned file with its own random secrets; the checkout's `.env` lacks `TRACER_SCOPE_ADMIN_PASSWORD` and was not touched) through `scripts/verify-browser.sh`, one stack at a time, torn down by the script. The live RustFS container `b817-rustfs` was removed afterwards.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 19 findings — high 0, medium 4, low 11, false 4, maybe-false 0 (findings of the same root cause or text share a row: blind 4, edge 2 and edge 6; blind 3 and edge 1; blind 6 and edge 3; blind 9 and edge 4 in part)
- findings:
  - `[false]` `[reject]` The plan file contradicts itself (unchecked tasks, empty logs) (blind 1) — a snapshot taken mid-review; the log and the result are written at finalization and no finding is deferred, so `deferred: []` is correct.
  - `[low]` `[patch]` `deferred-work.md` §8.17 has no verification line while §8.16 does (blind 2) — the section now carries a `검증 상태` line with what the orchestrator ran.
  - `[low]` `[reject]` The upload route does not check that the named material exists, is in the topic or is already requested; an upload after the request is `reserved` and never flipped (blind 3; edge 1) — the removal list names every non-committed reservation of the target regardless of state (`reserved_uploads`), so the next pass deletes it and holds the request open until its expiry; the handler refuses a requested material; a route check would need a workbench read and still race the request. `docs/pilot-operations.md` now says an upload after the request is removed by the next pass.
  - `[medium]` `[patch]` Any member can link an upload to any material id (another topic's included), which lists the key and holds that material's deletion at `blobs-not-removed` for an hour per upload (blind 4; edge 2; edge 6) — `RemovalTargets` now carries the registrant and `with_reserved_uploads` keeps only the registrant's reservations (nobody else can revise the material, so no other upload can ever become its revision); `the_removal_deletes_an_upload_reserved_for_the_material_and_only_that_one` (`deletion_progress.rs`) puts a foreign upload under the target and asserts it neither blocks nor is deleted; docs state the rule.
  - `[low]` `[reject]` Expiry is judged on the clock of the checking host, not the server that stamped the reservation (blind 5) — the pilot runs the server, daemon and CLI against one host clock and one database; skew is an operations matter shared by the existing reservation expiry itself.
  - `[low]` `[patch]` A reservation read that fails aborts the removal before the stored texts are erased (blind 6; edge 3) — `deletion_progress::remove` now erases the texts first and reads the reservations afterwards; the failure is still an error and never "no uploads".
  - `[low]` `[reject]` `unconfirmed()` lists file originals only while `unconfirmed_uploads()` lists uploads (blind 7) — both are documented by what they list and only tests call them; `blobs_removed()` covers both, which is what every judgement uses.
  - `[false]` `[reject]` Cleanup claims a flipped row and deletes without proof, after which a late `put` lands unproven (blind 8) — reclaimed rows stay on the removal list and the pass proves them absent after expiry; the conformance target scenario now runs `reclaim_expired` after the request and asserts both uploads are `Reclaimed` and still listed (gap-test added by this triage).
  - `[low]` `[reject]` The `BlobRef::of(key, &[])` probe assumes every store answers non-`Missing` for a stored object (blind 9) — `get` checks absence before the digest on every store (memory, local, S3); the memory path is exercised by `deletion_blobs` with stored bytes and the S3 path by the live test; a stored zero-byte object reads `Ok` and is `StillStored` (edge 4).
  - `[low]` `[patch]` Docs do not say what happens to uploads from clients that send no `material`, or to uploads after the request (blind 10) — added to the `docs/pilot-operations.md` paragraph. The stale "register in `pg/migrate.rs`" is a plan instruction only: PG migrations are picked up by the migrator (conformance on PostgreSQL ran 0022).
  - `[false]` `[reject]` A zero-byte stored object under an upload key reads as absent (edge 4) — `read_missing` treats `Ok` as `StillStored`; only `Missing` passes.
  - `[low]` `[reject]` A batch holding an attachment write and a deletion request for the same material resolves differently per backend (edge 5) — the request command writes one event and no attachment; no command builds such a batch.
  - `[medium]` `[patch]` Nothing tests that `deletion_progress::remove` (the automatic and the requester's removal) lists uploads, nor the uploads-only `holds_blobs()` gate (gap) — the new `deletion_progress.rs` test above fails when `with_reserved_uploads` is removed from `remove` (checked) and covers an uploads-only material.
  - `[false]` `[reject]` The PG migration and flip are only run in the PG suites (gap other 1) — `cargo xtask conformance` ran PostgreSQL 18.6 with the new `attachment_lifecycle_target` and the material-deletion cases (exit 0).
  - `[low]` `[reject]` No test upgrades a Turso file that holds reservation rows through `reservation_target` (gap other 2) — the migration is idempotent by its column check, which every reopen of a conformance database passes through; the add-column statement is exercised on every fresh file.
- Intent-alignment lens: descriptive. Reading implemented: R-A (explicit link, flip at the request commit, removal list with the 8.16 key proof and the expiry rule), connector overlap pinned by tests of the existing stream fence. Divergence it names: the refusal is asserted at the `CommitPort`/conformance surface, not through the revision command (the handler already refuses a requested material, `text_blocked`; the verify text names application and conformance tests), and "late write finished" is modelled by expiry, as stated in the Design Notes.
- Mutations (reverted): disabling the flip failed the material-deletion and attachment-lifecycle conformance; dropping the target match failed the lifecycle conformance; ignoring the expiry rule failed 2 `deletion_blobs`, 1 `deletion_completion` and 1 `recovery_deletion` test; removing `with_reserved_uploads` from `remove` failed the new progress test.

## Auto Run Result

**Done.** (status `done` as for every other ticket of the epic; the follow-up review is recommended below.)
- **Scope:** a revision upload names the material it revises (`?material=<id>`); the reservation records it. The commit of a deletion request moves that material's `reserved` uploads to `reclaiming` in the same transaction on memory, Turso and PostgreSQL, so a later revision commit is `Conflict`; a commit that attaches an upload to another material than its target is `Conflict` too. The removal list names every non-committed upload reserved by the registrant for the material; the erase pass, the restore confirmation and the completion judgement delete each key, read it `Missing`, prove its history empty (8.16) and run the bucket check once, and count it removed only after its reservation expired. The adoption and import-again overlap tests pin `Conflict` with no stored body.
- **Files changed:** `crates/application/src/{ports/persistence.rs,services/{attachments,blob_erasure,deletion_targets,deletion_completion,deletion_progress}.rs,recovery_erasure.rs,testkit/commit_memory.rs,testkit/conformance/{attachment_lifecycle.rs,persistence.rs,persistence/material_deletion.rs,persistence/material_deletion/erasure.rs},lib.rs}`, `crates/adapters/src/{pg/topic_store.rs,turso/{commit,mod}.rs}`, `migrations/0022_reservation_target.sql`, `migrations-turso/0011_reservation_target.sql`, `crates/server/src/attachments.rs`, `crates/web/src/{upload,form,material_forms}.rs`, tests (`crates/application/tests/{deletion_blobs,deletion_completion,deletion_progress,recovery_deletion,connector_refresh,connector_failures,online_material,workbench}.rs`, `crates/adapters/tests/s3_blob_store.rs`, `crates/server/tests/attachment_access.rs`, `e2e/attachments.spec.ts`), `docs/pilot-operations.md`, `deferred-work.md`, this plan.
- **Review breakdown:** 19 lens findings in 15 rows: 5 patched entries (2 medium: the registrant filter, the progress-removal test; 3 low: removal order, docs, deferred-work verification line), 0 deferred, 10 rows rejected with reasons (4 false, 6 low) — all in the Review Triage Log. No high.
- **Follow-up review recommended: true.** Two medium entries were patched. The unverified risk: the registrant-only filter and the text-first removal order were added after the lenses ran and were checked by tests and mutation only, not by a second review pass.
- **Verification (`RUST_LOG=warn`, logs under `/tmp/b817`):** `cargo fmt --all -- --check` exit 0; `cargo clippy --workspace --all-targets --features turso -- -D warnings` exit 0; `cargo clippy -p ideapot-web --target wasm32-unknown-unknown --features web --lib -- -D warnings` exit 0; `cargo test -p ideapot-application` exit 0 (before and after the patches); `cargo test -p ideapot-server -p ideapot-cli` exit 0; `cargo test -p ideapot-web --features server` exit 0; `cargo test -p ideapot-adapters --features s3 --lib s3_blob` exit 0; live `cargo test -p ideapot-adapters --features s3 --test s3_blob_store -- --ignored` against run-owned RustFS 1.0.4 exit 0 (17 passed, before and after the patches); `cargo xtask conformance` exit 0 twice (memory, Turso, PostgreSQL 18.6, transcripts identical, `attachment_lifecycle_target` and the material-deletion cases included); compose e2e `attachments.spec.ts` and `deletion-audit-flow.spec.ts` (`--project=existing`) on the PG and the Turso stack, `check:helpers` and `typecheck` inside the run, each 5 passed, exit 0; `cargo xtask verify` exit 0 ("ALL GUARDS PASSED").
- **Mutation checks (reverted):** disabling the flip failed the material-deletion and attachment-lifecycle conformance; dropping the target match failed the lifecycle conformance; ignoring the expiry rule failed 2 `deletion_blobs`, 1 `deletion_completion` and 1 `recovery_deletion` test; removing `with_reserved_uploads` from `remove` failed the new progress test; making the connector harness satisfy every stream-version fence failed both overlap tests.
- **Residual risks:** an upload that names no material keeps the old gap (deleted only when its reservation is reclaimed); on PostgreSQL an upload reserved in the instant the request commits stays `reserved` but is still listed and removed by the next pass; "late write ended" is the reservation's expiry (a write stalled past the TTL is not seen); an upload made after the request is removed only by the next pass (no scheduler); the live RustFS tests are `#[ignore]` and an operator environment run is not recorded; the flip and the target match are not run through the revision command itself (the handler already refuses a requested material).

## Follow-up Review (2026-12-18)

A read-only review of commit 3228534 returned four claims. Each was checked against the code; all four were real and are fixed. The test column names what fails when the fix is reverted (mutation-checked, reverted afterwards).

| # | Claim | Verdict | Fix | Test that fails without it |
|---|-------|---------|-----|----------------------------|
| F1 | The request-time flip matches only the material id, so another member naming a hidden material has their reservation flipped, and a later registration yields an expired-upload error instead of a target mismatch | confirmed + fixed | The server upload now judges the target before reserving (`store_revision_attachment`): only the registrant of a visible, unblocked material of this topic gets a targeted reservation. Everyone else gets the `404` a missing material gets, and nothing is reserved or stored, so no other member's reservation ever carries a target. The storage flip cannot tell the registrant from another member (the registrant is only in the ledger stream), so it is scoped by topic only | `revision_upload::only_the_registrant_reserves_a_key_for_a_material_and_everyone_else_gets_the_missing_answer`; server `attachment_access` (member, hidden material, missing material: identical answer, nothing reserved) |
| F2 | The removal list and the flip scope by registrant but not by topic | confirmed + fixed | `RemovalTargets::with_reserved_uploads` filters registrant **and** the material's topic; the flip in memory, Turso and PG adds `topic_id = <request's topic>` | `revision_upload::the_removal_list_names_only_the_registrants_uploads_under_the_materials_topic`; conformance `attachment_lifecycle_target` (a registrant upload under another topic naming the material stays `reserved`) on all three backends |
| F3 | `recovery-apply` reads reservations inside the trace before text is erased; a failed read leaves restored text | confirmed + fixed | `erase_restored` traces, erases text, then reads reservations; a failed read fails the pass with the texts already erased (the order the ordinary pass has). `count_unerased` reads them as before | `recovery_deletion::reservations_that_cannot_be_read_fail_the_trace_instead_of_listing_no_uploads` now asserts the text is still readable after `count_unerased` and erased after the failing `erase_restored` |
| F4 | A targeted upload can reserve and put bytes after a pass already confirmed removal; nothing rejects a reservation naming a requested material | confirmed + fixed | `store_revision_attachment` takes the material's deletion guard (the one the request holds across its decision and commit), reads the snapshot **after** acquiring it, refuses a material whose deletion was requested with the same `404` as every other refusal, reserves, releases the guard and only then puts the bytes. A reservation therefore exists before the request commits (the commit moves it to `reclaiming`, and every later pass lists it) or is refused. The refusal is the single not-revisable answer: it does not tell a non-registrant, or anyone who cannot see the material, that a request exists | `revision_upload::an_upload_waiting_on_the_deletion_guard_judges_the_request_that_committed_meanwhile`, `a_revision_upload_after_the_request_is_refused_and_stores_nothing`; server `attachment_access` (an upload after the registrant's request is refused with the answer every refusal gives and reserves nothing) |

Behaviour change: an upload with `?material=<id>` for a material the caller did not register, cannot see, that is not in this topic, that does not exist or whose deletion was requested is now `404` (it was `200` with a dangling target). Uploads without `material` are unchanged. The earlier "Residual window" (a reservation inserted while the request commits) is closed for the server path.

Residual risk: the storage-level flip and `reserved_uploads` do not know the registrant; they rely on the server path never creating a target for anyone else. A caller that reserves through the port directly can still create such a reservation.

Verification (original exit codes, `RUST_LOG=warn`, inherited `CARGO_TARGET_DIR`, logs under `/tmp/f817`): `cargo fmt --all -- --check` 0; `cargo clippy -p ideapot-application -p ideapot-adapters -p ideapot-server --all-targets --all-features -- -D warnings` 0; `cargo test -p ideapot-application` 0 (includes the new `revision_upload`); `cargo test -p ideapot-server --test attachment_access --features server` 0; `cargo xtask conformance` 0 (memory, Turso, PostgreSQL, transcripts identical); compose e2e `attachments.spec.ts` + `deletion-audit-flow.spec.ts` on PostgreSQL and Turso, one run-owned stack at a time (`COMPOSE_ENV_FILES=/tmp/f817/run.env`), 0 and 0, both stacks torn down by the script; `cargo xtask verify` 0. The live RustFS `--ignored` tests were not rerun: no blob-store code changed.

Mutation checks (each reverted): dropping the topic filter from the memory flip failed `revision_upload` (removal-list test); dropping the topic filter from the removal list failed the same test; removing the registrant check failed the registrant test; moving the guard key off the material failed the guard test; swapping text erasure after the reservation read failed `recovery_deletion`.

## Design Notes

**Why the link is explicit:** nothing else ties a reservation to a material before the revision commits; inferring it from principal and topic would delete unrelated uploads (epic assumption). The flip uses the existing `reclaiming` state: it is already refused by the commit transition, claimed first by cleanup, and carries no new state in the schema.

**Why expiry bounds a late write:** the upload route puts right after it reserves and every store request is bounded by the client timeout, far below the reservation TTL; a write that began under the reservation therefore ended by its expiry. The pass deletes at once anyway (early removal) but does not call the key removed before then.

**Residual window:** on PostgreSQL a reservation inserted by an upload that read "no request yet" in the instant the request commits is `reserved` for a requested material; the removal list still names it (every non-committed reservation of the target), and the revision handler refuses the material.

## Verification

A8: original exit codes, run-owned logs under `/tmp/b817`, `RUST_LOG=warn`, inherited `CARGO_TARGET_DIR`; run-owned RustFS container and compose env/project names.

**Commands:**
- `cargo fmt --all -- --check`; clippy with `-D warnings` for `-p ideapot-application -p ideapot-cli -p ideapot-server -p ideapot-web --all-targets` and `-p ideapot-adapters --features s3,turso,pg --all-targets` -- exit 0
- `cargo test -p ideapot-application` (the named tests: `deletion_blobs`, `deletion_completion`, `deletion_progress`, `recovery_deletion`, the connector overlap tests, workbench/online_material) -- exit 0
- `cargo test -p ideapot-adapters --features s3 --lib s3_blob`; live `--test s3_blob_store -- --ignored` against RustFS -- exit 0
- `cargo xtask conformance` (memory, Turso, PG) and the ignored PG suites -- exit 0
- compose e2e `attachments.spec.ts` and `deletion-audit-flow.spec.ts` on one run-owned stack, `check:helpers` + typecheck -- exit 0
- `cargo xtask verify` -- exit 0; `tickets.py status epic-audit-and-deletion` -- no problems
