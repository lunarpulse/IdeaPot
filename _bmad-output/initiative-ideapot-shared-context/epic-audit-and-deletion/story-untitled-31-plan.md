---
title: '8.31 첨부 버전 목록과 로컬 임시 파일까지 확인해야 제거로 판정한다'
type: 'bugfix'
ticket: '31'
created: '2026-12-18'
status: 'done'
baseline_revision: '2ba41452365bee77a48b708e6e56126461104ab4'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-30-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** The per-key proof that a deleted attachment holds nothing is read from a store that can answer wrongly. (S6/DEL-06) `parse_version_page` accepts a `?versions` response that ends right after `<IsTruncated>false</IsTruncated>` without closing `</ListVersionsResult>`, and silently skips a valid entry opened as `<Version` + newline + `>`, so a cut-off or misread inventory is positive evidence of absence. (S8) The CLI loopback S3 stub always answers an empty version listing, even for an object it stores, so it vouches for a populated key while the live plain-bucket contract requires `Integrity`. (S4) The local store stages plaintext in `.<key>.<uuid>.tmp`, hard-links it to the key and ignores unlink errors; `delete` removes only the public name and `confirm_key_unretained` always succeeds, so a surviving staging link is reported removed.

**Approach:** Parse the whole listing as XML (complete root, names compared by local element name, any XML whitespace, namespace or attributes) so anything unreadable is `Storage` and a matching key on any page is `Integrity`. Make the loopback stub list the current objects as null-version entries. Make the local store's `delete` remove the key's staging links as well as the final file, and `confirm_key_unretained` refuse (`Integrity`) while either exists.

## Boundaries & Constraints

**Always:**
- A listing is proof only after the root element `ListVersionsResult` is read to its end, `IsTruncated` is `true`/`false`, every `Version`/`DeleteMarker` child of the root has a `Key` child, and every page was read. Anything else (cut-off, not XML, wrong root, DOCTYPE, content after the root, entry without key, character reference in a key, truncated without usable next marker) is `BlobStoreError::Storage`, never an empty listing.
- A `Version` or `DeleteMarker` child of the root whose `Key` text equals the key exactly (after XML unescaping of the predefined entities) is `Integrity`, whatever its tag whitespace, namespace prefix or attributes. A complete listing naming only other keys proves absence.
- The loopback stub (`crates/cli/tests/support/mod.rs`) lists, for `?versions&prefix=P`, each stored object whose key starts with `P` as a `<Version>` with `VersionId` `null`, `IsLatest` true; an empty listing only when none matches.
- Local `delete(key)` removes only files named exactly `.<key>.<32 hex>.tmp` for that key (staging first, then the final file); other keys' files and staging files are never touched. `confirm_key_unretained(key)` is `Integrity` when the final file or such a staging file exists, `Storage` when the root cannot be read (a missing root holds nothing). `put`'s flow, the marker and `holds_objects` are unchanged.
- Failing-first: each finding gets a test that fails on the current code before its fix; a finding that does not reproduce is recorded as refuted with the observed listing/file state and its change is not made.

**Never:**
- No change to `BlobStorePort::put`, `BlobEraserPort` signatures, `blob_erasure.rs`, the S3 bucket-level checks (`inspect_bucket`, `xml_text`/`has_element` stay for them), server/daemon composition, or attachment keys.
- Do not start 8.32-8.34. No new store state (locks, journals) for the local store.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Cut-off root | last page `...<IsTruncated>false</IsTruncated>` with no `</ListVersionsResult>`, or corruption after a closed root | proof is `Storage` | not an empty list |
| Whitespace entry | `<Version\n>` / `<Version >`, `<s3:Version xmlns:s3=..>`, `<Key >` spacing, naming the key on any page | `Integrity` | n/a |
| Other keys only | complete pages naming only `KEY0`, `KEY/a` | `Ok(())` | n/a |
| Loopback put/delete | stub holds the key | per-key proof `Integrity`; after delete the same proof `Ok(())` | n/a |
| Staging link survives | committed file plus `.KEY.<uuid>.tmp` hard link | `confirm_key_unretained` `Integrity`; `delete` removes both, then `Ok(())`; neighbour key and its staging link untouched | root unreadable: `Storage` |
| Final gone, staging remains | only the staging link | `confirm_key_unretained` `Integrity` | n/a |

</intent-contract>

## Code Map

- `crates/adapters/src/s3_blob.rs` -- `parse_version_page` (l.~423-470) is the S6 site: replace the substring scanning with a `quick_xml::Reader` walk (pattern: `extraction.rs::document_paragraphs`, `check_end_names = true`, `Event::GeneralRef` via `resolve_predefined_entity`); keep `VersionPage`, `Markers`, `walk_versions` and its error texts' meaning; unit tests in the module (`mod tests`, helpers `page`, `walk`, `KEY`, `NS`). The existing test `an_entry_in_an_unexpected_form_or_a_character_reference_proves_nothing` holds the `<Version xmlns="x">` case, which is now valid XML naming the key (becomes `names_key`); self-closing `<DeleteMarker/>` and char references stay errors. `xml_text`/`has_element` remain for `inspect_bucket`.
- `crates/adapters/Cargo.toml` -- `s3` feature gains `dep:quick-xml` (already an optional dependency of `extract`, already in `Cargo.lock`).
- `crates/adapters/src/local_blob.rs` -- `delete` and the `BlobEraserPort::confirm_key_unretained` impl (l.~133-165); staging name format is `.{key}.{Uuid::simple()}.tmp` in `put`.
- `crates/adapters/tests/s3_blob_store.rs` -- add non-ignored `blob_proof_*` tests that run `inspect_key`/`inspect_key_paged` against an in-process tokio TCP responder serving canned `?versions` bodies (the file's live-RustFS tests stay `#[ignore]`).
- `crates/adapters/tests/local_blob_store.rs` -- add `blob_proof_*` tests (`TempRoot`, `LocalBlobStore`, `std::fs::hard_link` to plant the surviving link).
- `crates/cli/tests/support/mod.rs` -- `answer`'s `versions` arm (l.~331-342) is the S8 site; `Stub` objects are `State.objects` (`BTreeMap<key,(bytes,etag)>`).
- `crates/cli/tests/workbench_deletion_removal.rs` -- add `blob_proof_*` test using `blob_settings(&Stub)`, `S3BlobStore::connect` and `BlobEraserPort::confirm_key_unretained` (put -> `Integrity` -> delete -> `Ok`).
- Do not change: `crates/application/src/services/blob_erasure.rs`, `s3_blob.rs` `confirm_key_unretained`/`inspect_key` signatures, the 8.30 marker code.

## Tasks & Acceptance

Stage rule: Stage 1 (tests only, no production change) until `## Implementation Notes` records the red run; the orchestrator runs every compiler and test. Stage 2 follows.

**Execution:**
- [ ] Stage 1: `crates/adapters/src/s3_blob.rs` unit tests, `crates/adapters/tests/s3_blob_store.rs`, `crates/adapters/tests/local_blob_store.rs`, `crates/cli/tests/workbench_deletion_removal.rs` -- `blob_proof_*` tests for S6 (cut-off root, corruption after a closed root, `<Version\n>`, prefixed/attributed entry naming the key on a later page, other-keys-only page ok), S4 (surviving staging link) and S8 (loopback put/refused/delete/ok) -- fail on current code.
- [ ] Stage 2: `s3_blob.rs` + `Cargo.toml` -- XML walk; `local_blob.rs` -- delete and confirm; `support/mod.rs` -- stub lists current objects; fix any test the stub change makes inconsistent.
- [ ] Docs: `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` new 8.31 section; any doc/comment claiming the local store or stub always confirms.

**Acceptance Criteria:**
- Given a version listing whose last page lacks the closing root or whose entry names the key with XML whitespace, namespace or attributes, when the per-key proof runs, then it is `Storage` for the first and `Integrity` for the second; a complete listing of other keys is `Ok`.
- Given the loopback store holds the key, when the proof runs, then it is `Integrity`, and `Ok` after the delete.
- Given a committed local file with a surviving staging hard link, when the key is deleted and confirmed, then both links are gone and the proof is `Ok`, or the proof is `Integrity`; other keys' files remain.

## Implementation Notes

Stage 1 was written by a blocking child `omp -p` (read/edit/write/grep/glob; prompt `/tmp/b831/p-stage1.txt`, output `/tmp/b831/stage1.out`). The orchestrator ran `cargo fmt --all` and the red run on the unchanged production code (`RUST_LOG=warn RUST_BACKTRACE=0`):
- `cargo test --no-fail-fast -p ideapot-adapters --features s3,local_fs --lib --test s3_blob_store --test local_blob_store blob_proof` exit 101 (log `/tmp/b831/red-ad.log`): lib 0 passed / 8 failed; `local_blob_store` 0 passed / 4 failed; `s3_blob_store` 1 passed / 4 failed (the passing one is the control "complete pages of other keys prove absence over HTTP"). S6/DEL-06 confirmed: a last page without the closing root and a page followed by nothing are accepted as an empty listing (`Ok`), `<Version\n>` and prefixed entries naming the key are skipped (`Ok`), a DOCTYPE and content after the root are not refused. S4 confirmed: `confirm_key_unretained` is `Ok` with a surviving `.<key>.<uuid>.tmp` hard link (and with the link alone), and `delete` leaves the link.
- `cargo test --no-fail-fast -p ideapot-cli --test workbench_deletion_removal blob_proof` exit 101 (log `/tmp/b831/red-cli.log`): 0 passed / 1 failed at "the stub holds the key, so it must not prove it absent". S8 confirmed.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 23 findings — high 0, medium 2, low 21, false 0, maybe-false 0 (blind 10 + edge 7 + verification-gap 2 + intent 4; edge 1 has two rows, 1a and 1b; grouped findings share a row; the intent lens reports no severity, its rows are graded here)
- reviewer note: four lenses ran as blocking child `omp -p` processes (read/grep/glob only, no skills, rules, context files or session), launched in one message with the prompts of the step file; diff `/tmp/b831/diff.patch` (54 kB, plan excluded), outputs `/tmp/b831/rev-*.out`.
- findings:
  - `[low]` `[patch]` blind 1 / intent 4 (the 8.31 note in deferred-work points at the plan for the post-fix results): the note now lists the post-fix commands and exit codes.
  - `[low]` `[reject]` blind 2 (`staging_links` reads the whole root per key, O(N) per key): the local store is the development and compose-e2e store (module doc); a removal pass handles the few keys of one request, and an index or per-key directory is a new layout the ticket does not ask for.
  - `[low]` `[reject]` blind 3 (a crashed `put` of a key that is never deleted keeps its staging file): not caused by this change and outside the ticket (erasure of a key the product removes); the staging file is found and removed the moment that key is deleted or proven. A sweep is new behavior.
  - `[low]` `[reject]` blind 4 (delete racing a `put` of the same key is unguarded and its retry claim untested): the key's write guard is the application layer's (`services/attachments.rs`, `blob_erasure.rs` treat an upload whose guard is held as `RetentionUnverified`), and a committed revision has no outstanding writer; the store adds no second lock (plan Never). The loser is a `Storage` failure that publishes nothing (its `hard_link` finds no staging file), as the 8.31 note says.
  - `[low]` `[reject]` blind 5 (responder task panic would make the Storage tests pass for the wrong reason): every test also asserts the request count, and the same responder serves the `Integrity` and `Ok` controls (`..._found_on_a_later_page...`, `..._other_keys_prove_absence_over_http`), which fail if it does not answer.
  - `[medium]` `[patch]` blind 6 / verification-gap 1 (repeated `Key`/`IsTruncated`, CDATA key, markup inside a value, predefined entities, a `Key` under another element, comment/PI after the root had no test; dropping the repeat check or the CDATA arm would keep every test green): `blob_proof_repeated_cdata_nested_and_misplaced_values_are_read_exactly` pins each.
  - `[low]` `[patch]` blind 7 / edge 1a (an XML declaration after the root is accepted): a `Decl` after the root or inside it is now `Storage` (only the prolog may hold it); pinned in the test above.
  - `[low]` `[patch]` blind 8 / edge 7 (the character-reference message names a key for any collected value; a reference in a marker now makes the walk `Storage`): the message says "value". The refusal itself stays: the old code left a reference in a next marker undecoded and walked on from a wrong position, which is the failure this ticket closes; pinned with a `NextKeyMarker` case.
  - `[low]` `[reject]` blind 9 (explicit `check_end_names`, root namespace unchecked, no body bound): the explicit setting is the repo's pattern (`extraction.rs`); names are matched by local name on purpose (the ticket requires namespace-independent matching); the body is already held whole by `bucket_request`, and a DOCTYPE (entity expansion) is refused.
  - `[low]` `[reject]` blind 10 (the stub does not escape keys, shadows `key`, never truncates): test-support code listing UUID keys; paging is pinned by the adapter responder tests.
  - `[low]` `[reject]` edge 1b (root namespace not compared with the S3 namespace): same as blind 9; a listing from another namespace naming the key is refused as `Integrity`, which is the safe side.
  - `[low]` `[patch]` edge 2 (a malformed attribute is accepted because only `local_name()` is read): `check_attributes` makes a malformed or duplicated attribute `Storage` on `Start` and `Empty`; pinned.
  - `[low]` `[reject]` edge 3 (an empty `<Key/>` counts as another key): the old reader accepted an empty key text the same way and S3 has no empty keys; not caused by this change and the page is otherwise complete.
  - `[low]` `[reject]` edge 4 (a directory named like a staging file makes `remove_file` fail forever): a directory with that name can only be planted by hand; the failure is `Storage`, i.e. unconfirmed, which is the safe side.
  - `[low]` `[reject]` edge 5 (a dangling symlink at the key path reads absent through `try_exists`): the product never creates symlinks (publication is a hard link) and a dangling link holds no bytes.
  - `[low]` `[reject]` edge 6 (a `put` between the listing and the final unlink can republish): same coordination as blind 4; a `put` that lands after the delete is a new object the next read sees as present, never a false absence, because the proof lists again.
  - `[low]` `[patch]` verification-gap 2 (the tests plant the name by hand; a changed `put` format would go unnoticed): `put` and the matcher now share `staging_name` and `the_name_put_stages_under_is_the_name_the_proof_looks_for` ties the two.
  - `[low]` `[reject]` intent 1 (the product surface — `deletion-status`/`attest` — is not driven for S8/S4): the verdict flow (`erase_blobs`, `confirm_removed`) is unchanged and pinned by the application tests; the stub test and the local store tests assert the exact port answers that flow reads (`Integrity` → `StillStored`), and a process test cannot reach "key absent but listing populated" through one stub state without a second fault injection seam.
  - `[low]` `[reject]` intent 2 (item 4's "coordinate with active writers" has no lock): see blind 4; coordination is the application guard plus the proof reading `Integrity` while a staging file exists.
  - `[low]` `[reject]` intent 3 (the S4 tests plant the link by hand and `put` still ignores the unlink error; S6 runs against a canned responder, not RustFS): by design; the proof and delete now cover the leftover (the finding's fix), `put`'s flow is a Never of the plan; the live RustFS tests stay `#[ignore]` and CI runs them (8.31 note (c)); the shared `staging_name` now ties the planted name to `put`'s.

## Design Notes

A listing parsed by substring cannot tell "no entries" from "unread"; reading the document to the closing root is the proof the whole answer arrived. The local store keeps no index, so the key's footprint is its final name plus its `.<key>.<32 hex>.tmp` staging names; the proof lists them rather than trusting the writer's best-effort unlink.

## Auto Run Result

**Status:** done. **Follow-up review recommended:** false (one medium entry patched, no high). Patched entries by verdict: medium 1 (blind 6 / verification-gap 1), low 5.

**Summary.** The per-key proof reads each `?versions` page as one XML document (`quick-xml`, `s3` feature): the root must close, only whitespace/comments/PIs may follow, names are matched by local name regardless of prefix, namespace, attributes or tag whitespace, an exact key on any page is `Integrity`, and anything unreadable is `Storage` (never an empty listing). The CLI loopback stub lists current objects as `null`-version entries, so its per-key proof is `Integrity` until the delete. The local store's `delete` removes the key's `.<key>.<32 hex>.tmp` staging links before its file and `confirm_key_unretained` is `Integrity` while the file or such a link exists (`Storage` when the root is unreadable); other keys' files and non-matching names are untouched.

**Findings.** S6/DEL-06 confirmed and fixed, S8 confirmed and fixed, S4 confirmed and fixed. None refuted: each reproduced red on the unchanged code (see Implementation Notes).

**Files changed.**
- `crates/adapters/src/s3_blob.rs`, `crates/adapters/Cargo.toml` -- XML walk for `parse_version_page`; `s3` feature gains `dep:quick-xml`; unit tests.
- `crates/adapters/src/local_blob.rs` -- `staging_name`/`staging_links`, `delete`, `confirm_key_unretained`.
- `crates/cli/tests/support/mod.rs` -- stub `?versions` lists current objects.
- Tests: `crates/adapters/tests/{s3_blob_store,local_blob_store}.rs`, `crates/cli/tests/workbench_deletion_removal.rs`, unit tests in `s3_blob.rs` and `local_blob.rs`.
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 8.31 section.

**Review.** Four lenses (blind, edge-case, verification-gap, intent-alignment), 23 findings: patches applied in 6 entries (blind 6/gap 1: tests for the fail-closed branches; blind 7/edge 1a: declaration after the root; blind 8/edge 7: message wording; edge 2: malformed attributes; gap 2: shared staging name; blind 1/intent 4: post-fix results in deferred-work), none deferred, the rest rejected with reasons in the log above.

**Verification** (orchestrator, `RUST_LOG=warn RUST_BACKTRACE=0`, `CARGO_TARGET_DIR` inherited; logs in `/tmp/b831`):
- red: `cargo test --no-fail-fast -p ideapot-adapters --features s3,local_fs --lib --test s3_blob_store --test local_blob_store blob_proof` exit 101 (lib 0/8, local 0/4, s3 1/4 with the control green); `cargo test --no-fail-fast -p ideapot-cli --test workbench_deletion_removal blob_proof` exit 101 (0/1).
- green after the patches: `cargo test --no-fail-fast -p ideapot-adapters --features s3,local_fs --lib --test s3_blob_store --test local_blob_store --test local_blob_identity` exit 0 (lib 53, local_blob_identity 4, local_blob_store 8, s3_blob_store 5 passed / 21 ignored live); `cargo test --no-fail-fast -p ideapot-cli` exit 0 (workbench_deletion_removal 23 passed); `cargo clippy --workspace --all-targets -- -D warnings` exit 0; `cargo fmt --all` clean.
- `cargo xtask verify` exit 0 (32 s, log `/tmp/b831/xtask2.log`, run on the final tree with this plan `done`; the `PC:` panic line in its log is the intended constitution self-check).
- Not run: the live-RustFS cases of `s3_blob_store.rs` (`#[ignore]`, CI runs them with `--ignored`); compose e2e (no e2e spec or runtime wiring changed).

**Residual risk.** A local `delete` overlapping a `put` of the same key can fail that `put` with `Storage` (nothing is published); key-level exclusion stays the application's. A character reference in a key or marker is refused rather than resolved (unchanged). The stub's listing is a model of RustFS's null-version entries, not RustFS itself.

## Verification

**Commands:**
- `cargo test -p ideapot-adapters --features s3,local_fs --test s3_blob_store --test local_blob_store blob_proof` -- expected: pass
- `cargo test -p ideapot-adapters --features s3 --lib s3_blob` -- expected: pass
- `cargo test -p ideapot-cli --test workbench_deletion_removal blob_proof` -- expected: pass
- `cargo xtask verify` -- expected: exit 0
