---
title: '8.26 내부 내보내기 사본과 과거 생성 초안까지 삭제를 확인한다'
type: 'bugfix'
ticket: '26'
created: '2026-12-18'
status: 'done'
baseline_revision: '7f1de133ce184c5fe2cc9b95b6170a02dad4f7e2'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-ai-24-plan.md'
warnings: []
deferred:
  - summary: >-
      No test drives the restore path (`erase_restored` after a backup restore) with an export bundle and a generated draft that name the deleted material.
    evidence: |-
      `recovery_erasure::erase_restored` calls the same `RemovalTargets::trace` and `erase_requested`/`read_back` that the stored_derivative scenarios cover on memory, PG and Turso, so the new kinds are erased and read back there; but `tests/recovery_deletion.rs`, `recovery_replay_scenario.rs` and `pg_recovery_replay.rs` hold no export or draft fixture, so the restore wiring for these kinds (a restored snapshot's delivery and generated streams) is untested.
    location: >-
      crates/application/src/recovery_erasure.rs:erase_restored
    severity: low
---

<intent-contract>

## Intent

**Problem:** A material deletion request lists and erases the original's versions, observations and AI outputs only (`RemovalTargets::trace`). Two stored copies of the material's text are never listed (DEL-02, DEL-03): (1) an export bundle that cites the material (a concept or relation sourced from it, or a draft whose text carries it) is stored whole as JSON under `HandoffExported.bundle`, and the bundle embeds the material title; deletion treats the export only as an outside copy, so the database copy survives `confirmed`; (2) every generated draft version (`DraftGenerated`, `DraftPartsRegenerated`) whose lineage names the material as evidence holds the title in its stored body (`render.rs` copies the evidence title); reads hide such a draft, the stored body stays.

**Approach:** Two new removal kinds. `ExportBundleCopy` lists the stored bundle body of every export that the completion already judges to carry the request's material (same predicate as `outside_copies`, now shared and extended with the drafts below). `GeneratedDraftBody` lists the stored body of every draft version (generated and regenerated, historical included) whose lineage names the material as evidence. Existing generic erase and read-back (`erase_requested`, `read_back`, completion `texts_read_removed`, recovery replay) then erase and prove them like any other listed text; the export event, digest, items, inputs, outside-copy notice and draft events stay in the ledger.

## Boundaries & Constraints

**Always:**
- Targets are derived from the ledger snapshot on each read (nothing stored); a target is "to be removed", never "removed" (module contract).
- A draft is affected when ANY lineage entry of its event (`DraftGenerated.lineage`, or any `DraftPartsRegenerated.parts[*].lineage`, copied parts included) has `source == Evidence` and `source_id == material`, or a `content` reference that is one of the request's already listed text refs. Every version of every kind on the topic's generated stream is judged, not only the latest.
- An export is affected when `outside_copies` marks it today (an input event is a registration/revision of the material, an input content ref is on the removal list, or an item is a concept meaning/relation version sourced from the material) OR an item is an `ArtifactDraft` whose `draft_event_id` is an affected draft event. `outside_copies` keeps reporting exactly those exports as outside copies (same `OutsideCopy` list, now also including an export of an affected draft); nothing says the downloaded file was recovered.
- New targets carry `material_id`, the request's `material_version`, `owner` = the exporting/generating member, `readers` = the material's readers; `content` = exactly one reference: the bundle, or the draft body. Erasure/read-back/completion/recovery code is not forked per kind.
- A fold failure of the delivery or concept state is an error from `trace` (never "no exports"). When the topic has no export and no draft nothing is folded.
- Unrelated exports (no cited material) and unrelated drafts keep their stored bodies, and export events, digests, draft events, bundle schema and reads of unaffected data are unchanged.

**Never:**
- Do not rewrite or delete ledger events, idempotency receipts, digests or the export/delivery records. Do not change which exports `outside_copies` reports except to add exports of affected drafts. Do not touch other tickets (8.27-8.34).
- No new storage, migration, port method or wire field: erase and read-back already take any `ContentRef`. No fix for a finding that does not reproduce: record it refuted with the stored refs and read results.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Export of a concept sourced from M | real `export_handoff` of that concept; bundle JSON holds M's unique title | trace lists `ExportBundleCopy` with the bundle ref; after `erase_requested` the content row, `erased` record and every table column (`holders_of(title)`) are gone; export event, digest, outside-copy entry stay | read-back fails -> `TextsNotRemoved`, never `confirmed` |
| Two draft versions with M as evidence (generated, then generated/regenerated again) | real `generate_artifact` twice (or regenerate) | trace lists one `GeneratedDraftBody` per version; both bodies absent and recorded as erased | same |
| Export that carries an affected draft | bundle item `ArtifactDraft` of an affected draft | bundle target listed; also an outside copy | same |
| Unrelated export / draft | export of a concept with no source; draft whose lineage never names M | not listed; stored body still readable and unchanged | none |
| Retry after a failed erase | `erase` fails for one target | that target `Unconfirmed(EraseFailed)`, request not confirmed; the retry converges | existing |
| No export, no draft | topic without delivery/generated events | no new targets, no fold work, behavior unchanged | none |

</intent-contract>

## Code Map

- `crates/application/src/services/deletion_targets.rs` -- `RemovalKind` (closed enum, add `ExportBundleCopy`, `GeneratedDraftBody`; docs list kinds), `RemovalTargets::trace` (builds targets from `Fold`/`snapshot.events`; AI outputs added last). Add the draft targets (scan `snapshot.events` for `DomainEvent::GeneratedArtifact`, stream `generated_artifact_stream_id(topic)`), then collect the listed refs, then the export targets using `fold_delivery`/`fold_concepts` (both `pub(crate)` in `services/delivery.rs`, `services/concept.rs`; folds fail with `WorkbenchError` -> map to `PortError`). `RemovalTarget.readers` is private: build the target inside this module.
- `crates/application/src/services/deletion_completion.rs` -- `outside_copies` (~418-467) and `cites_material` (~471-495): move the export predicate into one function that `trace` and `outside_copies` both call (e.g. `pub(crate) fn exports_carrying(snapshot, material_id, listed, draft_events)` in `deletion_targets.rs`); `texts_read_removed` and `read_back` need no change.
- `crates/domain/src/delivery/events.rs` (`HandoffExported.bundle/items/inputs`, `ExportedItem::ArtifactDraft{draft_event_id}`), `crates/domain/src/artifact/generated/events.rs` (`DraftGenerated.{body,lineage}`, `DraftPartsRegenerated.{body,parts}`, `LineageSource::Evidence` has `source_id` = material id and `content` = its title ref): read only.
- `crates/application/src/services/content_erasure.rs` (`erase_requested`, `read_back`), `recovery_erasure.rs`, `services/blob_erasure.rs`, `deletion_progress.rs`: generic over targets; check each `RemovalKind` match/exhaustiveness and test expectations (`material_deletion.rs:1978`, `material_deletion/erasure.rs:310-316,558-561`, `tests/deletion_completion.rs:1238-1376` writes export fixtures as raw events: its expectations may now include bundle targets).
- Tests: `crates/application/tests/deletion_dependents.rs` (memory; `World`, `delete`, `trace`; add `stored_derivative_*`), shared conformance scenario `crates/application/src/testkit/conformance/persistence/stored_derivative.rs` (new; register in `persistence.rs` next to `ai_receipt`, export `run_stored_derivative`), runners `crates/application/tests/persistence_conformance.rs`, `crates/adapters/tests/pg_persistence_conformance.rs` (`#[ignore]`, `--features pg`), `crates/adapters/tests/turso_persistence_conformance.rs` (`--features turso`): test names `stored_derivative_conformance`. Fixtures to reuse: `artifact_generated::fixture(h, owner, member)` (official record whose premise P cites material `MATERIAL` titled "Pilot log"; a real `generate_artifact` PRD draft embeds that title), `delivery_export::prepared` pattern (real `create_concept`, `export_handoff` with a digest helper), `material_deletion::{Rig, delete, request_event}`, `PersistenceHarness::holders_of` (all text/blob columns), `content_eraser`.
- Docs: `docs/` statements saying exports or generated drafts are not part of deletion (grep "bundle", "generated draft", "outside"); `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` add the 8.26 section (form of 8.24/8.25).
- Do not change: wire, migrations, adapters' `erase`, `crates/cli`, scripts.

## Tasks & Acceptance

Stage rule: do **Stage 1 only** (failing tests, no production change) until `## Implementation Notes` records the red run (the orchestrator runs every compiler and test and writes it). Stage 2 follows.

**Execution:**
- [x] Stage 1: `crates/application/src/testkit/conformance/persistence/stored_derivative.rs` (new), `persistence.rs`, three runners -- scenario `stored_derivative` through real commands: seed via `artifact_generated::fixture`; real `generate_artifact` twice (two versions that carry the unique title; also assert the title is really in both stored bodies first), a real concept sourced from `MATERIAL` and a real `export_handoff` of it (assert the bundle body holds the title and the export event's `bundle` ref reads it), an unrelated concept export and an unrelated draft (hand-committed `DraftGenerated` whose lineage never names the material is acceptable). Request deletion of `MATERIAL` (`delete`), `RemovalTargets::trace`: assert the kinds/refs listed, erase through `content_eraser`, then read the content store directly for the bundle and both versions (all `None`, erased records present), `holders_of(title)` empty, the export event/digest/outside copy and draft events intact, unrelated bundle/draft bodies unchanged, and the completion/erasure report `texts_removed`; a faulty eraser keeps the request unconfirmed. Must fail on the current code on memory, PG and Turso.
- [x] Stage 1: `crates/application/tests/deletion_dependents.rs` -- `stored_derivative_*` memory tests on `World` (hand-written raw export/draft events are fine here): bundle and both draft versions listed with exact refs and kinds, regenerated version listed, an export of an affected draft listed, unrelated export/draft not listed, `visible_to` a stranger sees none of them, a retry converges.
- [x] Stage 2: `deletion_targets.rs`, `deletion_completion.rs` -- implement the two kinds and the shared predicate as in the Code Map; update the module doc and `RemovalKind` docs; adapt exhaustive matches.
- [x] Stage 2: existing tests/docs/`deferred-work.md` -- update expectations that the two kinds change; fix docs claims that exports/drafts are not deleted; add the 8.26 section.

**Acceptance Criteria:**
- Given a real export of a concept sourced from material M whose title is unique, and two stored draft versions whose lineage cites M as evidence, when M's deletion request is erased, then before completion the content store answers none for the bundle body and both draft bodies, each with an erasure record, `holders_of(title)` is empty on memory, PG and Turso, and a failed or unreadable read-back keeps the request `TextsNotRemoved`.
- Given the same state, when completion is judged, then the export still appears as an outside copy (never as retrieved), the export event, digest, items, delivery statements and the draft events remain, and an unrelated export bundle and unrelated draft body are still readable and byte-identical.
- Given a finding that does not reproduce with a real export or draft generation, then no production change is made for it and the plan records it refuted with the stored refs and read results.
- `cargo test -p ideapot-application --test deletion_dependents stored_derivative`, `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance stored_derivative -- --include-ignored`, `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance stored_derivative` pass; the new tests fail on the pre-change code.

## Implementation Notes

Stage 1 was written by a blocking child `omp -p` (read/edit/write/grep/glob). The orchestrator ran `cargo fmt --all`, then the red runs (`RUST_LOG=warn`, logs `/tmp/b826/red-*.log`, production code unchanged):
- `cargo test -p ideapot-application --test deletion_dependents stored_derivative` exit 101: 1 passed, 5 failed (listing is empty where the two bundle copies and three draft bodies are expected; bundle `d40b` still stored; failed erase leaves no unconfirmed target; the two fold-failure tests expect an error from `trace`). The one passing test is the "no export, no draft" guard.
- `cargo test -p ideapot-application --test persistence_conformance stored_derivative`, `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance stored_derivative` and `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance stored_derivative -- --include-ignored` all exit 101 at assertion (1): the removal list of the stored copies is `{}` where it must hold both bundles and both draft bodies. The scenario first asserts that the unique title really is in both draft bodies and in the concept bundle (real `generate_artifact` x2, real concept, real `export_handoff`), so DEL-02 and DEL-03 both reproduce through real commands on all three backends.
- Orchestrator fix to the child's scenario before the red run: only the newest draft of a kind can be exported (`items.rs` `draft`), so the export-with-draft step exports PRD v2, not v1 (it first stopped at "exportable preview").

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 28 findings (blind 14, edge 5, verification-gap 2, intent-alignment 7) — high 0, medium 2, low 20, false 6, maybe-false 0
- reviewer note: four lenses ran as blocking child `omp -p` processes (read/grep/glob only, context-free; prompts verbatim from the step file, outputs `/tmp/b826/rev-*.out`), launched in one message; the diff file `/tmp/b826/diff.patch` held the tracked diff plus the new scenario file.
- findings:
  - `[low]` `[patch]` blind 1 / edge 3: an export that carries only the OfficialRecord item is judged `false` by `carries_material` and was not in any test — evidence: its bundle embeds premise evidence titles, but `official_inputs()` records the evidence entry with the title ref as an input content, so the inputs branch of `exports_carrying` already lists it; pinned with a real OfficialRecord-only export in the conformance scenario (export 4; listed, erased, outside copy) — green on memory, PG and Turso.
  - `[false]` `[reject]` blind 2: version scoping (a draft citing another revision is erased) — a deletion request makes every version of the material removable (`trace` lists all versions and the registration title); a draft cites the title whatever the version, so erasing all of them is the contract.
  - `[false]` `[reject]` blind 3: no fixpoint over chains — a draft lineage never cites another draft's body; a regenerated draft's copied parts keep their own lineage, which the any-part check covers; no other path carries a draft's text into a draft.
  - `[medium]` `[patch]` blind 4 / intent (real vs fixture): the regenerated path was covered only with fabricated events — added a real `update_artifact` after a real objection (`Competing::NewObjection`) to the conformance scenario: version 3 is a real `DraftPartsRegenerated`, holds the title before the removal, is listed and erased on memory, PG and Turso.
  - `[low]` `[patch]` blind 5: nothing read the drafts after the erase — the scenario now reads `ArtifactService::read_reflected` after the removal: it succeeds, no draft text holds the title, a draft with no body reads `SourceUnavailable`.
  - `[low]` `[defer]` blind 6 / verification-gap 1 / intent (surfaces): no restore-path test for the new kinds — `erase_restored` uses the same `trace`/`erase_requested`/`read_back`, covered by the scenarios; the restore wiring has no export/draft fixture. Recorded in frontmatter `deferred`.
  - `[low]` `[patch]` blind 7: the deferred-work Verification bullet had no evidence — rewritten with the final commands.
  - `[false]` `[reject]` blind 8: no consumer of the closed enum updated — `RemovalKind` is matched only in the application crate; the build with the new variants, `clippy -D warnings` and `cargo xtask verify` passed with no other match.
  - `[low]` `[reject]` blind 9: the analysis runs twice and error causes are dropped — `trace` and `outside_copies` are separate reads of the same snapshot (as before); `PortError::Unavailable` carries a closed message by design; the cost is two scans of in-memory events, no one would meet it.
  - `[low]` `[reject]` blind 10: duplicated test helpers between `deletion_dependents.rs` and `stored_derivative.rs` — integration test crate and testkit module cannot share a private helper without widening the testkit API for a few lines.
  - `[false]` `[reject]` blind 11: `unwrap_or` principal fallback — the memory harness has exactly one fixture principal and checks none (same pattern as `run_material_deletion`); replacing it with `expect` failed the memory run (observed), so it stays with a comment.
  - `[low]` `[reject]` blind 12 / edge 4: magic numbers and a test passing through the listed-text branch — the title ref is always on the list, so both branches (`Evidence` source id and listed text) select the same drafts; a fixture that separates them cannot exist for a registered material.
  - `[low]` `[reject]` blind 13: exports made after the request — the list is derived on each read, so a later export that carries the material is listed too; no new behavior to pin.
  - `[low]` `[reject]` blind 14: oversized docs line — the paragraph keeps the file's wrapping style; the operator guidance on the downloaded file (not recovered) is the existing sentence.
  - `[low]` `[patch]` edge 1 / edge 5: `trace` folded the delivery state for every topic, against the plan's "nothing is folded" — `exports_carrying` now returns early without a `Delivery` event; the two fold-failure tests (Delivery events on the wrong stream) still reach the error.
  - `[false]` `[reject]` edge 2: an export whose inputs name an affected draft without an `ArtifactDraft` item — a bundle carries a draft only as an `ArtifactDraft` item (`items.rs draft`), and `draft_inputs` is recorded with it, so the case cannot occur.
  - `[low]` `[reject]` verification-gap other: callers of a failing `trace` — `deletion_progress::remove` and `erase_restored` already `?` the trace; the new failure needs a corrupt delivery stream, and the retry reports it as before.
  - `[low]` `[reject]` intent (ledger vs stored text): the diff selects by ledger lineage, not by scanning stored text — the ticket words it as "근거를 거쳐"; `holders_of(title)` (all columns) proves nothing else holds the title, and over-inclusion cannot leave a copy.
  - `[low]` `[reject]` intent (unique title): the scenario reuses "Pilot log" — the scenario first asserts the title is in the bundle and in every draft body, and `holders_of` finds no other holder before the removal besides those bodies.
  - `[false]` `[reject]` intent (red first / disproof): red runs on memory, PG and Turso before any production change are recorded above; both findings reproduced through real commands, so no refutation branch applies.
  - `[low]` `[reject]` intent (outside notice extended): exports of an affected draft are now also outside copies — intended in the plan; still no recovery claim.
  - `[low]` `[reject]` intent (fold failure fixtures): wrong-stream events are the only way a fold fails; that is the case the code guards.

## Auto Run Result

- **Status:** done, route full (blocking child `omp -p` implementers: Stage 1 tests, Stage 2 fix, one patch round; read/edit/write/grep/glob only), review thorough (four blocking child `omp -p` lenses, read-only).
- **Summary:** a material deletion request now lists, besides the original's own copies, `GeneratedDraftBody` (the stored body of every generated and regenerated draft version, historical included, whose lineage names the material as evidence or carries a listed text) and `ExportBundleCopy` (the stored bundle of every export that the completion judges to carry the material, now also an export of such a draft). The generic erase, read-back, completion and recovery code erases and proves them; the export events, digests, items, delivery statements, outside-copy notices and draft events stay, and an unrelated bundle and draft keep their bodies. A delivery or concept state that cannot be folded is an error from `trace`, not "no exports".
- **Files changed:** `crates/application/src/services/deletion_targets.rs` (two kinds, `drafts_naming`, `exports_carrying`, `carries_material`, `trace`); `crates/application/src/services/deletion_completion.rs` (`outside_copies` uses the shared predicate); `crates/application/src/testkit/conformance/persistence/stored_derivative.rs` (new shared scenario: real generate x2, real concept export, official-only export, export of the newest draft, real objection and `update_artifact`, unrelated bundle and draft, failed/unreadable erase, retry, `holders_of`, drafts read after the erase), `persistence.rs`, `artifact_generated.rs`, `material_deletion.rs` (test support); `crates/application/tests/persistence_conformance.rs`, `crates/adapters/tests/{pg,turso}_persistence_conformance.rs` (runners `stored_derivative_conformance`); `crates/application/tests/deletion_dependents.rs`, `deletion_completion.rs` (memory tests); `docs/pilot-operations.md`; `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (8.26 section); this plan.
- **Per finding:** DEL-02 confirmed and fixed (the stored bundle of an export of a concept sourced from the material holds the title and survived the deletion; red on memory, PG and Turso through a real `export_handoff`). DEL-03 confirmed and fixed (both generated versions and a real regenerated version hold the title and survived; red the same way).
- **Review breakdown:** 28 findings in 22 log rows (rows group findings with one root cause) — patches applied 5 rows (one medium root cause: real regeneration; four low: official-only export pin, read after erase, verification bullet, early return), deferred 1 row (low: restore-path fixture), rejected 16 rows with reasons in the log (6 of the 28 findings `false`); follow-up review recommended: false (no `high`, one medium root cause patched).
- **Verification (`RUST_LOG=warn`, logs under `/tmp/b826`):** red before the fix: `deletion_dependents stored_derivative` exit 101 (1 passed, 5 failed), `persistence_conformance`, `turso_persistence_conformance` and `pg_persistence_conformance stored_derivative -- --include-ignored` exit 101 at assertion (1). Green after the patches: `cargo test -p ideapot-application --test deletion_dependents stored_derivative` exit 0 (6 passed); `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance stored_derivative -- --include-ignored` exit 0; `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance stored_derivative` exit 0; `cargo test -p ideapot-application --test persistence_conformance stored_derivative` exit 0; earlier full runs of `deletion_dependents`, `deletion_completion`, `deletion_progress`, `deletion_connectors`, `deletion_blobs`, `recovery_deletion`, `material_deletion`, `persistence_conformance` and `--lib` exit 0; `cargo fmt --all -- --check` exit 0; `cargo clippy -p ideapot-application -p ideapot-adapters --features ideapot-adapters/pg,ideapot-adapters/turso --tests -- -D warnings` exit 0; `cargo xtask verify` exit 0 (ALL GUARDS PASSED, 279 s including the test runs above); `tickets.py status epic-audit-and-deletion` recorded below.
- **Residual risks:** the restore path for the new kinds is covered only through the shared trace/erase code (deferred, low); the deletion list is derived from ledger lineage, so a draft or bundle that carries the title without a ledger link (none exists in the product today) would not be listed; the downloaded export file is outside the product and stays reported as an outside copy, never as recovered.

## Design Notes

The bundle is never read back by the product (the export read recomputes the bundle from current state and compares its digest), and a missing draft body already reads as `SourceUnavailable`, so erasing both removes no live behavior. `holders_of` is the full-column search that proved the 8.24 receipt copy; the same search proves nothing else holds the title.

## Verification

**Commands (A8; `RUST_LOG=warn`; logs under run-owned `/tmp/b826`):**
- the three commands of AC 4 -- exit 0 (red on pre-change code)
- `cargo fmt --all -- --check`, `cargo clippy -p ideapot-application -p ideapot-adapters --features pg,turso --tests -- -D warnings` -- exit 0
- `cargo xtask verify` -- exit 0
- `uv run _bmad/method/scripts/tickets.py --project-root . status epic-audit-and-deletion` -- `problems` empty
