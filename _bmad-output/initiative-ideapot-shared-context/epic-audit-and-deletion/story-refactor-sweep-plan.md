---
title: '8.11 Refactor sweep: duplicated read-back, helper and test code left by the deletion and audit entries'
type: 'refactor'
ticket: '11'
created: '2026-12-17'
status: 'done'
baseline_revision: 'a61b2888f5d4ffed0a62ba9f96b7a8586b9eb162'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/epic-audit-and-deletion.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/tickets.toml'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/deferred-work.md'
  - '{project-root}/CONVENTIONS.md'
warnings: ['oversized']
deferred:
  - summary: >-
      The `deletion-copy register|gone` request gate (`open_with_request`) has no CLI-level test.
    evidence: |-
      The gate moved from two untested inline copies; `ensure_request` is tested alone and `register_copy` is tested directly, but nothing drives the CLI against a topic that lacks the request id.
    location: >-
      crates/cli/src/deletion.rs open_with_request
    severity: low
  - summary: >-
      `material_target` argument order is untested at `read_workbench_material_state_reflected`.
    evidence: |-
      Three other callers exercise the helper; this call site had no test before the change and both ids are `&str`.
    location: >-
      crates/web/src/workbench.rs material_target
    severity: low
---

<intent-contract>

## Intent

**Problem:** Entries 8.1–8.10 added the deletion path (request, dependent copies, text and blob erasure, recovery replay, completion judgment, requester progress) and the stream-checkpoint audit path. Each entry was reviewed in isolation, so the same read-back checks, helpers, SQL fragments and test scaffolding now exist in two or more places, a few items are wider or more cloned than needed, and two residual risks the plans recorded are test hygiene: the `withhold_replay` withholding branch has no test, and erased plain question/step outputs and summaries have no fixture of their own.

**Approach:** Merge only duplicates whose bodies are the same, narrow visibility, drop clones, and add the two missing tests. The ticket's own scope holds: no unimplemented feature and no policy change. The delete conformance states and the checkpoint verify results must be identical before and after.

## Boundaries & Constraints

**Always:**

- Behavior is byte-identical: same `Unconfirmed` reasons in the same order, same CLI output lines and exit codes, same SQL text, same wire and i18n strings, same transcripts written by `cargo xtask conformance`.
- Every merge keeps the call order of port calls (for example `erase` is not called for an empty reference list; `confirm_unretained` runs once after the deletes).
- Search the file and the workspace for remaining uses after removing an item (CONVENTIONS `Delegated edits`); a removed name leaves no alias.
- New tests pin an existing behavior only. If a new test shows the current behavior is wrong, stop changing that item, record it in Implementation Notes and report it; do not fix behavior in this ticket.

**Never:**

- Product behavior changes, new features, new events, migrations, wire fields, `Msg` variants, or removal of the `#[server]` endpoint `read_workbench_material_reflected`.
- Merging the two `AiImpact::evaluate` calls in `sharing.rs` (different snapshots), the `erase_restored` blob guard (a missing `blobs` port maps to `false`), or the turso `verify_snapshot` boundary read (lazy `command_id` read).
- The i18n duplicate-message merge (renumbers `example_index`) and e2e edits (no browser run in this ticket).
- Residual risks that need a behavior change: the 8.7 orphaned request that is erased on restore, the bucket-level-only `confirm_unretained`, the 8.7 replayed-request re-request `Unavailable`. They are reported, not fixed.
- `#[allow]` additions, deleting or weakening a test.

## I/O & Edge-Case Matrix

| Scenario | State | Expected | Error handling |
|---|---|---|---|
| Text read-back | refs stay stored / read fails / erasure record missing / all gone | `StillStored` / `Unreadable` / `NoErasureRecord` / `Removed`, same as before, in `erase_requested` and in recovery's `texts_read_removed` | unchanged |
| Blob read-back | `get` returns bytes / other error / `Missing` | `StillStored` / `Unreadable` / `Removed` after delete; recovery counts only `Missing` as gone | unchanged |
| Attest and ensure_request | unknown request, store failure | `NoSuchRequest` / `Unavailable` | unchanged |
| Retention date | `--retain-until` valid, non-date, leap day, epoch | same micros or the same usage error | unchanged |
| Replayed receipt that carries an answer | receipt answer present, source deletion requested | answer replaced by `ModelAnswer::withheld()` (pinned by a new test) | — |
| Erased plain turn and summary | request made, text erased | session loads, question empty, answer withheld, summary withheld (pinned by a new test) | — |

</intent-contract>

## Code Map

Candidates were found by three read-only scouts over the epic diff (`git diff adc3736 HEAD`); each cites file:line at HEAD `a61b288` and finds by name, not line.

- **Application (`crates/application/src`):** `services/content_erasure.rs` `erase_one` and `recovery_erasure.rs` `texts_read_removed` (same `get` then `erased` read-back); `services/blob_erasure.rs` `delete_and_read_again` and `recovery_erasure.rs` `blobs_read_removed` (same `Missing` check); `services/deletion_completion.rs` `attest_inventory`, `ensure_request` (same error map; `attest_inventory` spells out `removed_by_reading`), `record_state` (kind filter that `confirm_deletions` already applies); `services/deletion_targets.rs` `Derivatives::of` and the `outputs` loop clones, `connector_lineage.rs` accessors added for them; `services/material_deletion.rs` `authorize` `administrators.clone()`; `checkpoint.rs` duplicated missing-prefix check in `push` and `close_current`; `services/ai_impact.rs` `DeletedOriginal` visibility; `testkit/commit_memory.rs` `memory_turn_text` paths; `testkit/conformance/persistence.rs` three identical `*_report` bodies; `testkit/recovery_replay_scenario.rs` `request_deletion` vs `stage_b`.
- **CLI and adapters:** `cli/src/deletion.rs` `replay_ports` vs inline `ReplayPorts` in `recovery.rs` (`pending_of`, `apply`), `register`/`gone` `ensure_request` match blocks, local civil-date pair; `cli/src/checkpoint.rs` inline civil-date arithmetic in `utc_from_unix`/`unix_from_utc`, canonical-UUID check in `ledger_id` and `Receipt::parse`, `publish`/`prune` store-config block, stale module doc (`prepare|sign|public-key|verify|publish`), duplicated positional args in the verify-ledger line; `checkpoint_store.rs` `hex` vs `recovery.rs` `hex`; `adapters/src/signing_key.rs` `verify_genesis_signature_bytes` pass-through wrapper; `adapters/src/pg/topic_store.rs` retained-copy `SELECT` repeated (turso already has `RETAINED_COPY_SELECT`).
- **Web, server, tests:** `web/src/materials.rs` `DeletionProgressView` (`p.clone()`, repeated stage matches), `PendingDeletionRecord` generation bump; `web/src/workbench.rs` id-parsing prologue in the four new server functions; `web/src/ai_output.rs` needless `into_owned`; `server/src/main.rs` needless `Arc` clones for the deletion runtime; `wire/src/workbench.rs` comment broken mid-sentence; application tests `deletion_*.rs`, `recovery_deletion.rs`, `material_deletion.rs` copy `id`/`person`/`reference`/`key`/`payload`/`pdf`; server tests `material_deletion*_access.rs` copy `actor`/`submit`/`memo`.
- **Residual-risk tests:** `application/tests/deletion_dependents.rs` `erased_outputs_of_every_purpose_still_read_as_withheld` (extend with plain turn and summary), `services/ai_session.rs` `withhold_replay` and its three callers.

## Tasks & Acceptance

**Execution:**

- [ ] **A. Application.** Apply the application items in the Code Map: shared text and blob read-back, `From<AssessError> for CopyError` and `removed_by_reading` reuse, dead `EffectKind` filter, `into_derivatives` and by-value loops, `authorize` borrow, checkpoint prefix helper, `ai_impact` visibility, testkit path and helper merges, and the shared test-helper module `tests/deletion_common/mod.rs` (keep `material_deletion.rs::person` local, keep the three `Faulty` stores separate). Add the two residual-risk tests.
- [ ] **B. CLI and adapters.** Apply the CLI and adapter items: one `replay_ports`, one `ensure_request` flow, one civil-date pair used by `deletion.rs` and `checkpoint.rs`, one canonical-UUID helper per crate, `open_store`, one `hex`, wrapper removal with callers migrated, pg retained-copy const, doc and argument-name fixes. Skip the pg/turso body-fetch and boundary predicate merges.
- [ ] **C. Web and server.** Apply the web, server and server-test items: borrowed `DeletionProgressView` data and helpers, one generation bump, one `material_target` prologue, `main.rs` moves, `ai_output` `Cow`, comment reflow, shared `actor`/`submit` for the three server tests in `tests/support/`.
- [ ] Record the changed files, anything skipped with the reason, and any behavior finding in Implementation Notes.

**Acceptance Criteria:**

- Given the code after the sweep, when `cargo xtask verify`, fmt, clippy (`-D warnings`, all features), the touched crates' tests, and the memory, Turso and (when reachable) PG persistence conformance run, then all pass and the conformance transcripts do not change.
- Given a replayed receipt that stores an answer for an output made from a requested original, when it is replayed, then the answer is withheld (new test; mutation of the guard fails it).
- Given a plain turn and a summary whose text was erased, when the session is read and presented, then the question is empty, the answer and summary are withheld and nothing errors (new test).
- Given `tickets.py status` for the epic folder, when run, then `problems` is empty and this plan has a filled `## Review Triage Log` and `## Auto Run Result`.

## Implementation Notes

Three `omp -p` edit-only children (no shell) implemented tasks A, B and C in parallel on disjoint files; the main session ran fmt, clippy and every test (logs under `/tmp/b811`). Baseline `a61b288`.

- **A (application):** `content_erasure::read_back` and `blob_erasure::read_missing` are the one text and blob read-back used by `erase_requested`/`erase_blobs` and by recovery's `texts_read_removed`/`blobs_read_removed`; `From<AssessError> for CopyError` and `removed_by_reading` (now `pub(crate)`) serve `ensure_request` and `attest_inventory`; the `EffectKind` filter in `record_state` is gone (`confirm_deletions` already keeps only `MaterialDeletionRequested`); `ConnectorLineage::into_derivatives` replaces `Derivatives::of` and seven clone accessors; the `outputs` loop and `authorize` no longer clone; `StreamWalk::check_prefix_complete` serves both checkpoint walk sites; `DeletedOriginal` is private; testkit `sibling_report` and `owner_workbench_command`; test helpers moved to `tests/deletion_common/{ids,people,contents,blobs}.rs`.
- **Deviation:** the plan named one `deletion_common/mod.rs`. The seven consumers use different subsets and a single module would be `dead_code` under `-D warnings` (an `#[allow]` is forbidden), so each test crate declares only the sibling modules it uses. `material_deletion.rs` keeps its own `person` (takes a `Uuid`); the three `Faulty` stores stay separate.
- **B (CLI/adapters):** one `replay_ports` (in `recovery.rs`), `open_with_request` for `register`/`gone`, `civil.rs` (one calendar pair for `deletion.rs` and `checkpoint.rs`, now with unit tests), `canonical_uuid`, `open_store`, `bytes::hex` (neutral module; review patch), `verify_genesis_signature_bytes` wrapper removed with its test caller migrated, pg `retained_copy_select!` macro (review patch: `concat!`, so the query stays a static string), module doc fixed. Skipped on purpose: `StoreConfig::parse` ledger id (accepts non-canonical UUIDs), the adapters' own UUID checks.
- **C (web/server):** `material_target`, borrowed `DeletionProgressView` data, `notice_of`, `next_generation`, `Cow` note, server `main.rs` moves, comment reflow, `tests/support/workbench.rs`. The two older material reads keep their inline prologue (not part of this epic). The unrecorded-access test now registers its material through the shared `memo`, so its body text is `# Unrecorded memo body`; the test asserts only the refusal and the event count.
- **Tests added:** `a_replayed_receipt_that_carries_an_answer_is_withheld_after_a_deletion_request` (breadth_depth; the guard forced off makes it fail: observed), the plain-turn and summary extension of `erased_outputs_of_every_purpose_still_read_as_withheld`, `a_check_is_told_in_the_tone_and_sentence_of_the_stage_it_found`, civil tests.
- **Behavior finding (not changed):** the erase pass lists only a turn's answer, so a plain turn's question text stays (matches the conformance comment); the "question reads empty" case holds only for a question erased explicitly, which production never does, so the test no longer asserts it. No service writes an answer into a receipt any more, so `withhold_replay` serves only receipts written before that change.
- Residual risks the plans recorded and left (behavior change needed): orphaned request erased on restore, bucket-level `confirm_unretained`, `Unavailable` on re-request after a restore; recorded in `deferred-work.md` "8.11".

## Plan Change Log

## Review Triage Log

### 2026-12-17 — Review pass
- verdicts: 20 findings — high 0, medium 0, low 14, false 6, maybe-false 0 (the intent lens's descriptive report is row 20 and claims no defect)
- findings:
  - `[false]` `[reject]` blind: `record_state` lost its kind filter, so non-deletion effects reach `confirm_deletions` — `confirm_deletions` keeps only `EffectKind::MaterialDeletionRequested` (`recovery_replay.rs`), so no other kind is read; `record_state` and the removed filter were redundant. Same claim from the intent lens.
  - `[low]` `[patch]` blind: `RETAINED_COPY_SELECT` costs a `format!` allocation and `AssertSqlSafe` per query — patched: `retained_copy_select!` macro with `concat!`, queries are static strings again; PG conformance re-run exit 0.
  - `[low]` `[reject]` blind: `connector_lineage` and `deletion_targets` import each other — intra-crate module cycle, no named caller that diverges; moving `Derivatives` is more than a direct correction.
  - `[low]` `[patch]` blind: `hex` lives in `recovery.rs` and `checkpoint_store.rs` imports it — patched: `crates/cli/src/bytes.rs`.
  - `[low]` `[patch]` blind: new `civil.rs` has no tests of its own — patched: known-day round trips (epoch, 1900-03-01, 2000-02-29, 2024-02-29, 1969-12-31) and a non-date check; the `--retain-until` parser's round-trip check is already pinned by the `deletion.rs` tests.
  - `[false]` `[reject]` blind: `unix_from_utc` may accept 2026-02-31 — unchanged arithmetic; the callers' validation is the pre-existing `unix_from_utc` and `parse_retain_until` round-trip check, covered by the existing tests that passed.
  - `[low]` `[reject]` blind: `verify-ledger` prints fields that always match — output contract kept unchanged on purpose; naming only.
  - `[false]` `[reject]` blind: public `verify_genesis_signature_bytes` removed without migration — workspace grep finds no other caller (only the migrated test and historical plan text); a clean cutover without alias is the repo rule.
  - `[low]` `[reject]` blind: `submit` now takes an explicit `command_id` — style preference; the three files already pass explicit ids elsewhere and both shapes are valid.
  - `[false]` `[reject]` blind: tests added inside a refactor diff change behavior — they pin existing behavior and are named in the plan as residual-risk tests; a mid-file `use` block in `breadth_depth.rs` was merged into the top imports (patched with the receipt-wrapper fix below).
  - `[low]` `[reject]` blind: unrelated doc comment reflow in `wire/src/workbench.rs` — the comment belongs to the epic's code and was broken mid-sentence; comment-only.
  - `[false]` `[reject]` blind: `main.rs` clone removal unverified — it compiles only if no later use exists; clippy `--all-targets` and the server tests passed.
  - `[low]` `[reject]` edge: the new summary assertion proves no presenter output — `SessionSummary` holds only the output ref, so the session view has no summary text to present; assertion kept as the strongest one available, the share-read path of an erased summary is recorded in `deferred-work.md` (e).
  - `[low]` `[patch]` edge: explicitly erasing a plain turn's question reaches a path production never takes — patched: the test no longer asserts the explicitly erased question; Implementation Notes record that a question is not a removal target.
  - `[low]` `[patch]` edge: `AnswerKeepingReceipts` does not forward `records_restrictions` — patched: forwarded to the inner port.
  - `[false]` `[reject]` edge: the plan names `deletion_common/mod.rs` but siblings exist — a fix would edit the plan; the deviation (dead_code under `-D warnings`) is in Implementation Notes.
  - `[low]` `[defer]` gap: no test for the CLI request gate of `deletion-copy register|gone` (`open_with_request`) — glue over a live backend moved from two untested copies; deferred (`deferred-work.md`).
  - `[low]` `[patch]` gap: the retry-notice tone and sentence mapping `notice_of` is untested — patched: unit test for the three stages; swapping two arms fails it.
  - `[low]` `[defer]` gap: `material_target` argument order untested at `read_workbench_material_state_reflected` — the order is exercised by three other callers and the site was untested before; deferred.
  - `[none]` `[reject]` intent-alignment: descriptive report (readings A–D; the diff implements a behavior-preserving sweep with two residual-risk tests; Verify lives at the conformance and checkpoint surface) — no defect claimed; the surfaces it names were run: `cargo xtask conformance` (memory, Turso, PG, transcripts identical), `ledger_verification` and CLI checkpoint tests.

## Auto Run Result

**Done.**
- **Summary:** behavior-preserving sweep of the deletion and audit code: one text read-back and one blob read-back shared by the erase pass and recovery, one `CopyError` mapping, no clones in target tracing and authorization, one checkpoint prefix check, narrower visibility, one CLI replay-port builder, request gate, calendar pair, `hex` and canonical-UUID helper, one store-config opener, the pass-through signature wrapper removed, a static-string pg retained-copy query, borrowed progress view data in the web crate, one id-parsing prologue for the four new server functions, and shared test fixtures. Two residual-risk tests were added (`withhold_replay` branch, erased plain turn and summary).
- **Files changed:** application `checkpoint.rs`, `recovery_erasure.rs`, `services/{ai_impact,blob_erasure,connector_lineage,content_erasure,deletion_completion,deletion_targets,material_deletion}.rs`, `testkit/{commit_memory,recovery_replay_scenario}.rs`, `testkit/conformance/persistence.rs`, tests `breadth_depth`, `deletion_{blobs,completion,connectors,dependents,progress}`, `material_deletion`, `recovery_deletion`, `signing_key_port`, new `deletion_common/*`; adapters `signing_key.rs`, `pg/topic_store.rs`; cli `bytes.rs` (new), `civil.rs` (new), `checkpoint.rs`, `checkpoint_store.rs`, `deletion.rs`, `main.rs`, `recovery.rs`; web `ai_output.rs`, `materials.rs`, `workbench.rs`; wire `workbench.rs`; server `main.rs` and tests `material_deletion*_access.rs`, new `support/workbench.rs`; `deferred-work.md`; this plan.
- **Review breakdown:** patches 6 rows (all low: pg static query, `hex` module, civil tests, explicit-question assertion removed, receipt-wrapper `records_restrictions` forward, `notice_of` test), deferred 2 (low: untested CLI gate, untested `material_target` order), rejected 12 rows with reasons in the log.
- **Follow-up review recommended:** false (no high or medium patched).
- **Verification (after the last edit, `RUST_LOG=warn`, logs under `/tmp/b811`):** `cargo fmt --all` exit 0; `cargo clippy -p ideapot-application -p ideapot-adapters -p ideapot-domain -p ideapot-wire -p ideapot-web -p ideapot-server -p ideapot-cli --features ideapot-adapters/pg,ideapot-adapters/turso,ideapot-adapters/s3,ideapot-adapters/local_fs,ideapot-web/server,ideapot-server/server --all-targets -- -D warnings` exit 0; wasm clippy exit 0; `cargo test -p ideapot-application -p ideapot-domain -p ideapot-wire --no-fail-fast`, `-p ideapot-web --features server`, `-p ideapot-server --features server`, `-p ideapot-cli`, `-p ideapot-adapters --features turso,s3,local_fs` exit 0 (before the review patches); after them `breadth_depth`, `deletion_dependents`, cli, web `materials`, Turso and PG persistence conformance exit 0; `cargo xtask conformance` exit 0 (three backends, transcripts identical); `cargo xtask experience-check` exit 0; mutant: `withhold_replay` guard forced off fails the new test (restored). `cargo xtask verify` exit 0 (ALL GUARDS PASSED); `tickets.py status epic-audit-and-deletion` problems empty.
- **Residual risks:** the orphaned-request erase on restore, bucket-level `confirm_unretained`, re-request `Unavailable` after a restore, and the unfixtured erased-summary share read are recorded in `deferred-work.md`; `into_derivatives` and the PG macro query are compiled and conformance-tested but the PG retention suite is the only end-to-end check of the retained-copy SQL; no e2e or browser run; the implementation and review lenses ran as `omp -p` children.

## Design Notes

Items were kept only when the two bodies are the same or the change is a pure move. Skipped by design: i18n message merge (renumbers indexes), `read_workbench_material_reflected` removal (drops an endpoint), pg/turso body-fetch and commit-boundary predicate merges (touch SQL and a lazy read on the audit path), turso Immediate-transaction preamble (borrow shape), e2e dedup (no browser run here).

## Verification

**Commands (A8: `set -o pipefail`, logs under `/tmp/b811`, `RUST_LOG=warn`):**

- `cargo fmt --all -- --check`
- `cargo clippy -p ideapot-application -p ideapot-adapters -p ideapot-domain -p ideapot-wire -p ideapot-web -p ideapot-server -p ideapot-cli --features ideapot-adapters/pg,ideapot-adapters/turso,ideapot-adapters/s3,ideapot-adapters/local_fs,ideapot-web/server,ideapot-server/server --all-targets -- -D warnings`
- `cargo clippy -p ideapot-web --features web --target wasm32-unknown-unknown -- -D warnings`
- `cargo test -p ideapot-application -p ideapot-domain -p ideapot-wire --no-fail-fast`; `cargo test -p ideapot-web --features server`; `cargo test -p ideapot-server --features server`; `cargo test -p ideapot-cli`; `cargo test -p ideapot-adapters --features turso,s3,local_fs`; Turso and PG conformance (`material_deletion`, retention) and `cargo xtask conformance`.
- `cargo xtask experience-check`; last `cargo xtask verify`.
