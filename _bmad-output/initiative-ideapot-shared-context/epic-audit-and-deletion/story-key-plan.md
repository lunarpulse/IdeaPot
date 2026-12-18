---
title: '8.16 첨부 key마다 객체 버전과 보존 여부를 확인한다'
type: 'feature'
ticket: '16'
created: '2026-12-18'
status: 'done'
baseline_revision: 'da169ccecf38dca18b69c037aa60c4fb703a7481'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/epic-audit-and-deletion.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-blob-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** A deleted attachment key counts as removed once `delete` succeeded, `get` says `Missing` and the bucket-level `confirm_unretained` (versioning, object lock, default retention of the bucket) passes. Nothing reads the key itself: an object version, a delete marker, or an object kept by per-object retention or a legal hold under that key is invisible when the bucket settings were changed after the last check or read as clean. The deletion report, the restore gate and the completion judgement can then say a file was removed while bytes remain.

**Approach:** The eraser port gets a per-key proof: the S3 store lists every page of the object versions and delete markers under the key and succeeds only when none exists (a version under retention or hold stays listed, so it is caught); a key whose history cannot be read to the end is unconfirmed. The erasure pass, the recovery read-only confirmation and so the completion judgement require that proof for every listed key in addition to the existing bucket check.

## Boundaries & Constraints

**Always:**

- The bucket-level `confirm_unretained` stays and still runs once per pass after the per-key proofs; the per-key proof is added, not substituted.
- Evidence order: a key whose version history shows anything maps to the existing `BlobUnconfirmed::StillStored`; a key whose history cannot be read to the end (HTTP/transport failure, non-success status, a response that is not a version listing, a truncated page with no usable or non-advancing markers) maps to the existing `RetentionUnverified`. No new `BlobUnconfirmed` variant, wire field or blocker code.
- A failed or unproven key proof is never success in `erase_blobs`, in `recovery_erasure::blobs_read_removed` (so `removed_by_reading`, `count_unerased`, `restore_apply`) and so in `deletion_completion::assess`.
- Every page of the listing is read; a page that names the key (a `<Version>` or `<DeleteMarker>` whose `<Key>` equals it exactly) ends the walk with "retained"; any other key sharing the prefix is ignored but its page is not the end of the walk.
- One key's failure does not stop the others; credentials and store messages never reach a report (closed reasons only).
- Memory and local blob stores keep their behavior: the per-key proof succeeds.

**Never:** change `BlobUnconfirmed`'s variants, the wire, `Blocker` codes, CLI exit codes or the recovery record; make the proof depend on the ETag; treat a failed listing as success or as "no versions"; delete versions or markers (this is proof, not erasure); add product code beyond the per-key proof and the key-level signed request it needs.

</intent-contract>

## Code Map

Baseline: HEAD at plan creation. Mechanism of the pass: `story-blob-plan.md` (8.6).

- `crates/application/src/ports/blob_store.rs` -- `BlobEraserPort` (only `confirm_unretained` today). Add required method `async fn confirm_key_unretained(&self, key: &BlobKey) -> Result<(), BlobStoreError>`: `Ok` = nothing is held under the key anywhere; `Integrity(_)` = a version/delete marker (including one under retention or legal hold) still exists; `Storage(_)` = the history could not be read to the end. Doc it, and update the trait doc. No default body (a default `Ok` would be fail-open).
- `crates/application/src/services/blob_erasure.rs` -- `erase_blobs`, `delete_and_read_again`, `read_missing` (used by `recovery_erasure.rs:28,209`). Add `pub(crate) async fn confirm_removed(blobs, blob) -> Result<(), BlobUnconfirmed>` = `read_missing` then the key proof (`Integrity` -> `StillStored`, any other error -> `RetentionUnverified`); `delete_and_read_again` calls `delete` then `confirm_removed`. `read_missing` becomes private if nothing else uses it. Update the module and `BlobUnconfirmed` docs (StillStored also = version history under the key; RetentionUnverified also = key history or bucket settings unproven). The bucket check after the loop is unchanged.
- `crates/application/src/recovery_erasure.rs` -- `blobs_read_removed` (line ~199) calls `confirm_removed` instead of `read_missing`; keep the final bucket check; update its doc comment.
- `crates/application/src/testkit/blob_memory.rs`, `crates/adapters/src/local_blob.rs` -- implement `confirm_key_unretained` as `Ok(())` with a one-line reason (a removed key keeps no bytes / memory keeps no history).
- `crates/application/src/testkit/conformance/blob_store.rs` -- `blob_eraser_conformance_suite`: after the existing deletes, `confirm_key_unretained` of both deleted keys succeeds (document that it says nothing about a stored key: S3 refuses one, memory/local do not).
- `crates/adapters/src/s3_blob.rs` -- `bucket_request` (signed request, retries) builds `{endpoint}/{bucket}[?query]`; refactor into a private `signed_request(settings, method, key: Option<&str>, query, headers, body)` that appends `/{key}`, keep `bucket_request` as the thin wrapper and add `pub async fn object_request(settings, method, key: &str, query, headers, body)`. Add `pub async fn inspect_key(settings, key: &BlobKey) -> Result<(), BlobStoreError>` and `pub async fn inspect_key_paged(settings, key, max_keys: usize)` (`inspect_key` = 1000): GET `?versions&prefix=<key>&max-keys=<n>[&key-marker=&version-id-marker=]` page by page. The page parser (private, pure, unit-testable) reads `IsTruncated`, `NextKeyMarker`, `NextVersionIdMarker` and the `<Version>`/`<DeleteMarker>` blocks' `<Key>`; a non-2xx status, an unreadable body, a 2xx body without a `ListVersionsResult` element, a truncated page without `NextKeyMarker`, or markers that equal the previous page's markers is `Storage`. The walk is a generic function over a page fetcher so unit tests drive it with canned pages (key only on page 2; other prefix keys on page 1; non-advancing marker; garbage). Keys are UUID strings (no URL escaping needed; reuse `location`'s `key.to_string()`). `impl BlobEraserPort for S3BlobStore` implements `confirm_key_unretained` via `inspect_key` (redact errors with `settings.redact`). Update the module header (it says legal holds/retention are covered by the object lock check only). Do not change `inspect_bucket`, `connect`, `put/get/delete`.
- `crates/adapters/tests/s3_blob_store.rs` -- live (`#[ignore]`) tests, same `with_bucket`/`fresh_settings` style (see the existing versioning test; extend `remove_bucket` so it also purges object versions, delete markers and holds of the test bucket through `object_request`/`?versions` so a versioned or locked test bucket is removed, never leaked). New tests: (1) positive control: a stored key -> `confirm_key_unretained` is `Err(Integrity)`; after `delete` it is `Ok`; an unrelated stored key is untouched. (2) versioning enabled after connect: a deleted key leaves versions and a delete marker -> `Err(Integrity)`; an untouched empty key still `Ok`. (3) object lock bucket created with header `x-amz-bucket-object-lock-enabled: true` (versioning is then on): an object put with `x-amz-object-lock-legal-hold: ON` and one with governance retention, deleted -> `inspect_key` is `Err(Integrity)` for both; after releasing the hold (PUT `?legal-hold` OFF) and removing the versions with the bypass header the key is `Ok`; if RustFS refuses any of these requests the test reports the exact status, never skips silently. (4) pagination: `inspect_key_paged(.., 1)` over a key with three versions finds it; over a key whose prefix is shared by three other objects (`<key>/a`..) and no entry of its own it walks all pages and is `Ok`. (5) a listing that cannot be read (wrong secret, missing bucket) is `Err(Storage)`, never `Ok`, and the message never contains the secret. (6) end to end: `erase_blobs` (the application service) over the live store with a bucket whose versioning was enabled after connect reports `Unconfirmed` for the key (not `Removed`), and `Removed` over a plain bucket.
- `crates/application/tests/deletion_blobs.rs`, `deletion_completion.rs`, `deletion_progress.rs`, `recovery_deletion.rs` -- each `Faulty` stub implements `confirm_key_unretained`. `deletion_blobs`: injectable per-key `retained` (`Integrity`) and `unreadable` (`Storage`); tests: retained key -> `StillStored` and the other key `Removed`; unreadable key -> `RetentionUnverified` and the other key `Removed`; the key proof runs after the key is `Missing` (record whether the key was still stored at the proof) and before the single bucket confirmation; healing then retrying reaches `Removed`; a failed delete keeps `DeleteFailed` (proof not asked). `recovery_deletion`: an injected key-proof failure makes `restore_apply`/`count_unerased` not confirm and the restored copy stays closed, healing confirms. `deletion_completion`: the same failure makes `assess` report `BlobsNotRemoved`, healing clears it. `deletion_progress`: stub returns `Ok(())`. Existing assertions about `confirmations() == 1` stay.
- `docs/pilot-operations.md` -- lines ~528-549 and the `blobs-not-removed` row (~656): the retention proof now includes reading every listed key's version history; say what an operator sees and that an unreadable history is the same refusal as an unreadable bucket setting. No new exit codes.
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- mark resolved: 8.6 "S3의 `confirm_unretained`는 bucket의 버전 보관…key별이 아니다"; 8.8 (e); 8.11 남김 (b). Add a `## 8.16` section: resolution record, what remains (a key proof is read-only and shows the state at its read; versions and holds are never deleted by the product; an S3 service that hides versions from the signed listing is not detected; operator must still run the live ignored tests).
- Do not touch: `crates/wire`, `crates/domain`, CLI source, e2e specs, the recovery record codec, `inspect_bucket`.

## Tasks & Acceptance

**Implementation agents edit files only (CONVENTIONS `Delegated edits`): no cargo, compiler, formatter or test runs. No one-off scripts that edit files (use the edit tool).**

**Execution:**
- [x] port + `blob_erasure.rs` + `recovery_erasure.rs` + memory/local/conformance -- per-key proof wired into every removal judgement
- [x] `s3_blob.rs` -- key-level signed request, paged version listing walk, `S3BlobStore::confirm_key_unretained`, unit tests of the parser/walker
- [x] `s3_blob_store.rs` -- live tests above incl. positive controls and the lock/hold bucket
- [x] application tests (four stubs, new cases) -- fault injection
- [x] `docs/pilot-operations.md`, `deferred-work.md`

**Acceptance Criteria:**

- **AC1 (live positive control):** Given live RustFS, when a key is stored, then the per-key proof is `Err(Integrity)`; when it is deleted in a plain bucket, `Ok`; a key kept as a version or delete marker, or under a legal hold or retention, is `Err(Integrity)`.
- **AC2 (every page):** Given a prefix shared by other objects and a page size of 1, when the proof runs, then every page is read and a key listed only on a later page is retained (unit); with none of its own entries the walk ends `Ok`.
- **AC3 (closed on failure):** Given a listing that fails, is not a version listing, or whose markers do not advance, when the proof runs, then it is `Err(Storage)`, which is `RetentionUnverified` in the report; it is never success in `erase_blobs`, `blobs_read_removed`/`restore_apply` or `assess`.
- **AC4 (existing contract kept):** Given the previous bucket check failing or a delete failing, then the reasons and the single bucket confirmation per pass are unchanged; memory and local stores behave as before.

## Implementation Notes

Edit-only agent (`omp -p`, blocking) for the implementation; nothing it wrote was compiled by it. Facts:

- The agent probed the live RustFS with signed `curl` (reading only) and confirmed `ListVersionsResult`, that its `NextKeyMarker` (it contains `[`, `:`, `,`) is accepted back percent-encoded, and the lock/hold/retention behaviour the live tests rely on. The orchestrator first explored the same with boto3 (`/tmp/b816/explore.py`, throwaway): an unversioned bucket lists the current object as version `null`, a versioned bucket keeps versions plus a delete marker after a delete, and a lock-enabled bucket accepts a legal hold and governance retention at put time and keeps both versions listed after a delete.
- Product code: `confirm_key_unretained` is a required `BlobEraserPort` method (no default). `confirm_removed` (`blob_erasure.rs`) = `read_missing` then the key proof; `erase_blobs` and `recovery_erasure::blobs_read_removed` use it, the bucket check stays once per pass after the key proofs. `Integrity` -> `StillStored`, anything else -> `RetentionUnverified`; no new variant, wire field or code. S3: `signed_request` shared by `bucket_request` and the new `object_request`; `inspect_key`/`inspect_key_paged` walk `?versions&prefix=&max-keys=` through `walk_versions` (a generic page walker) and `parse_version_page`; markers are percent-encoded; a repeated marker pair is `Storage`.
- The walker rejects any repeated marker pair (not only the previous page's): slightly stricter than the plan, fail-closed.
- Orchestrator compile fixes: `fetch_update` -> `try_update` in a new `recovery_deletion` stub (deprecated under toolchain 1.99, clippy `-D warnings`); `cargo fmt` reformatted names and imports. Nothing else needed a fix; the Send-future risk the agent named did not materialise.
- Mutation checks (reverted): making `confirm_removed` ignore the key proof failed 3 `deletion_blobs` tests; making `S3BlobStore::confirm_key_unretained` return `Ok` failed 3 live tests (stored key, versioned-after-connect, `erase_blobs` end to end).
- A stale `.env` of this checkout lacks `TRACER_SCOPE_ADMIN_PASSWORD`; the e2e runs used a run-owned env file (`COMPOSE_ENV_FILES=/tmp/b816/run.env`, made from `.env.example` with random secrets) and `scripts/verify-browser.sh` with its own project names. The existing `.env` was not touched.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 17 findings — high 0, medium 1, low 13, false 3, maybe-false 0
- findings:
  - `[medium]` `[patch]` S3 version-listing permission undocumented; a missing permission makes every key `RetentionUnverified` with no hint (blind 1) — `docs/pilot-operations.md` now names `s3:ListBucketVersions` and the refusal.
  - `[low]` `[patch]` S3-compatible services without `ListObjectVersions` can never complete (blind 2) — same docs paragraph; `deferred-work.md` 8.16 (f).
  - `[low]` `[patch]` The hand-rolled parser skips an entry opened as `<Version attr>` or `<Version/>` and reads a clean page (blind 3; edge 1) — `parse_version_page` now errors on those forms; unit test `an_entry_in_an_unexpected_form_or_a_character_reference_proves_nothing`.
  - `[low]` `[reject]` The page walk has no upper bound (blind 4; edge 3) — a repeated marker pair already ends it; an endless run of fresh markers needs a hostile or broken operator-owned service, each request has the 30 s timeout, and a page cap is a guard for a state nothing shows reachable.
  - `[low]` `[patch]` The port contract says `Ok` = nothing held but memory/local answer `Ok` for a stored key (blind 5) — doc now states the proof is only meaningful after a `Missing` read and why the shared suite asks deleted keys only.
  - `[low]` `[patch]` Core S3 behaviour is covered by ignored, unrun tests and the 8.16 section has no verification line (blind 6) — the tests were run live by the orchestrator (see Auto Run Result) and `deferred-work.md` 8.16 now carries a `검증 상태` line.
  - `[false]` `[reject]` The plan file is inconsistent (empty triage, unchecked tasks, `deferred: []`) (blind 7) — a snapshot of the plan mid-review; the record is filled at finalization and no finding was deferred, so `deferred: []` is correct.
  - `[low]` `[patch]` Delete-marker-only keys read as "still stored" and a permission failure as an unreadable bucket setting (blind 8) — docs paragraph says a delete marker alone holds no bytes but is refused (the bucket check refuses versioned buckets anyway) and that a refused listing is the same refusal; no new reason by the epic assumption.
  - `[false]` `[reject]` Other consumers of the S3 backend (CLI stub for `recovery-check`, backup scripts) may break (blind 9) — the CLI test stub serves the recovery record bucket, not the blob store; no listed key means no `?versions` request; `cargo xtask verify` runs the CLI suites and the e2e specs for deletion ran on PG and Turso compose stacks (9 passed each).
  - `[false]` `[reject]` Required trait method may have unseen implementors; test-only public API (blind 10) — workspace `clippy --all-targets` of application, adapters (`s3,turso,pg`) and cli compiled every implementor; `bucket_request` is already public for the same test use.
  - `[low]` `[patch]` Docs: one over-long line, and no mention that the check costs one request per key (blind 11) — wrapped; the cost sentence is in the new paragraph.
  - `[low]` `[patch]` A numeric character reference in a listing key or marker is not decoded and the retained entry is missed (edge 2) — an entry key with `&#` is an error.
  - `[low]` `[reject]` A truncated page without `NextVersionIdMarker` sends only the key marker (edge 4) — the target key sorts first in its own prefix listing, so a page that cut inside it already names it and ends the walk `Integrity`; the skipped versions would be a sibling's.
  - `[low]` `[reject]` Live-test helper `purge_versions(Some(key))` reads only the first unpaged listing (edge 5) — test buckets hold a handful of entries; a leftover makes the following assertion fail loudly.
  - `[low]` `[reject]` `remove_bucket` discards purge failures (edge 6) — same `let _` cleanup convention as before this change; bucket names are unique per test and a leaked bucket is invisible to other tests.
- Gap lens: no findings (it confirmed the CI runs the ignored tests at `.github/workflows/ci.yml:153`, that Memory, Local and S3 are the only implementors, and that both removal paths use the proof).
- Intent-alignment lens: descriptive. Reading implemented: a per-key proof inside the removal, recovery and completion judgements (R1) with the adapter function also public (R2); legal hold and retention are caught through the listing rather than by querying `?retention`/`?legal-hold` per version (R3 not taken: the plan's Design Notes give the reason, a held version cannot be removed so it stays listed and makes the key unconfirmed either way); live tests assert at the adapter and port surface plus one `erase_blobs` end-to-end case, application fault injection at the port seam. `connect` refuses a versioned or locked bucket, so held objects reach the report only through a bucket changed after connect, as the live end-to-end test does.

## Design Notes

**Why the listing alone is the retention/legal-hold proof:** an object version under retention or a legal hold cannot be physically removed, so it stays in `?versions` under its key; an object that is absent from the full listing holds no hold or retention. Reading `?retention`/`?legal-hold` per version would only classify a version that already makes the key unconfirmed. A delete marker alone holds no bytes but shows the key's history was versioned; it is treated as retained (fail closed), and the bucket check refuses a versioned bucket anyway.

**Why the walk reads every page:** the key sorts before its prefix siblings, so the first page names it when it exists, but the proof does not rely on the service's ordering: it ends early only on a hit and otherwise reads to the last page.

## Auto Run Result

**Done.** (status `done` as for every other ticket of the epic; the first pass patched only low entries and one medium docs entry, so `followup_review_recommended: false`.)
- **Scope:** every listed file key now needs a per-key proof next to the bucket check: `BlobEraserPort::confirm_key_unretained`. The S3 store lists every page of `?versions&prefix=<key>` and refuses a key with any version or delete marker (including objects under retention or a legal hold); a history it cannot read to the end is unproven. The erasure pass, the recovery read-only confirmation (`restore_apply`, `count_unerased`) and the completion judgement (`assess`) refuse on either, as `StillStored` / `RetentionUnverified`. No new reason, wire field or exit code.
- **Files changed:** `crates/application/src/ports/blob_store.rs`, `services/blob_erasure.rs`, `recovery_erasure.rs`, `testkit/blob_memory.rs`, `testkit/conformance/blob_store.rs`, `crates/adapters/src/local_blob.rs`, `crates/adapters/src/s3_blob.rs`, `crates/adapters/tests/s3_blob_store.rs`, `crates/application/tests/{deletion_blobs,deletion_completion,deletion_progress,recovery_deletion}.rs`, `docs/pilot-operations.md`, `deferred-work.md`, this plan.
- **Review breakdown:** 17 lens findings in 17 rows: 9 patched (1 medium docs, 8 low), 0 deferred, 8 rejected with reasons (3 false, 5 low). No high.
- **Verification (logs under `/tmp/b816`, `RUST_LOG=warn`, run-owned RustFS `b816-rustfs` on 127.0.0.1:19816, run-owned compose env file and projects):** `cargo fmt --all -- --check` exit 0; clippy `-p ideapot-adapters --features s3,turso,pg --all-targets`, `-p ideapot-application -p ideapot-cli --all-targets` with `-D warnings` exit 0 (after the `try_update` fix, and again for adapters after the review patches); `cargo test -p ideapot-application --test deletion_blobs --test deletion_completion --test deletion_progress --test recovery_deletion` exit 0 (10, 14, 8, 27 passed); `cargo test -p ideapot-adapters --features s3 --lib s3_blob` exit 0 (15 passed); live `cargo test -p ideapot-adapters --features s3 --test s3_blob_store -- --ignored` exit 0 (16 passed, before and after the review patches, positive controls included); mutation checks failed the expected tests (see Implementation Notes); `cargo xtask conformance` exit 0 (memory, PostgreSQL, Turso; transcripts identical); compose e2e `deletion-audit-flow.spec.ts` + `material-deletion.spec.ts` with `check:helpers` and `typecheck` on one PG stack, exit 0 (9 passed), then one Turso stack, exit 0 (9 passed), both torn down; `cargo xtask verify` exit 0 (ALL GUARDS PASSED, run after the review patches and this record's fill) and `tickets.py status epic-audit-and-deletion` with `problems` empty at finalization.
- **Residual risks:** the proof shows the state at its read; no product code deletes versions, markers or holds; a service that hides versions from the signed listing is undetected, and one without version listing (or credentials without the list permission) keeps every key unconfirmed (fail closed); the existing e2e specs do not upload a file and delete it, so the compose stacks do not exercise the new request (the live Rust tests do, over the same RustFS image); one request per key per pass, check or status read; a lock/hold bucket can be reached by `erase_blobs` only after connect (connect refuses one).

## Verification

A8: original exit codes, run-owned logs under `/tmp/b816`, `RUST_LOG=warn`, inherited `CARGO_TARGET_DIR`; run-owned RustFS container `b816-rustfs` on `127.0.0.1:19816`.

**Commands:**
- `cargo fmt --all -- --check`; clippy `-p ideapot-adapters --features s3,turso,pg --all-targets`, `-p ideapot-application --all-targets`, `-p ideapot-cli --all-targets` with `-D warnings` -- exit 0
- `cargo test -p ideapot-application --test deletion_blobs --test deletion_completion --test deletion_progress --test recovery_deletion` and `cargo test -p ideapot-adapters --features s3 --lib s3_blob` -- exit 0
- `cargo test -p ideapot-adapters --features s3 --test s3_blob_store -- --ignored` against the live RustFS -- exit 0
- PG/Turso conformance (`cargo xtask conformance` or the ignored PG/Turso suites that touch the blob eraser) -- exit 0
- compose e2e `deletion-audit-flow.spec.ts` on one run-owned stack with `check:helpers` and typecheck -- exit 0
- `cargo xtask verify` -- exit 0
- `tickets.py status epic-audit-and-deletion` -- no problems
