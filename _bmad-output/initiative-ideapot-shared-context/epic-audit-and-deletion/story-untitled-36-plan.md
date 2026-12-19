---
title: '8.36 원자료 삭제 뒤 모델이 파생 본문을 보내거나 다시 저장하지 못하게 한다'
type: 'bugfix'
ticket: '36'
created: '2026-12-18'
status: 'done'
baseline_revision: 'a26f2a5e4ef52e89f14b631af856031dc1d5e136'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter', 'edge-case-hunter', 'verification-gap', 'intent-alignment']
review_loop_iteration: 0
followup_review_recommended: true
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-ai-28-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-35-plan.md'
warnings: []
deferred:
  - summary: >-
      The private question still assembles claim records whose lineage event belongs to an original whose deletion was requested before the call, so its answer can be rooted in a requested original; only the race is fenced (8.28), the already-requested case is not excluded as it now is for breadth/depth and automatic questions.
    evidence: |-
      `ask_question_with_progress` builds its perspectives with `ContextAssembler::perspectives` (unchanged here); the 8.36 red tests showed the same shape for breadth/depth and automatic questions (`..._requested_before_the_call_...`, `Ok` before the fix). Not run against the private question: the ticket scopes the four other services and forbids changing the private question.
    location: >-
      crates/application/src/services/context_assembler.rs:perspectives, crates/application/src/services/ai_session.rs:ask_question_with_progress
    severity: low (unverified)
---

<intent-contract>

## Intent

**Problem:** 8.28 fenced the deletion *roots* of the private question and the share summary (`AiImpact::provenance_roots`, `TopicSnapshotGuard::with_deletion_roots`), and left open (its `deferred` item and `deferred-work.md` 8.28 (c)) whether the four other model-call services -- automatic questions (`automatic_questions.rs`), breadth/depth check (`breadth_depth.rs`), wording clarification (`wording_clarification.rs`) and claim drafts (`claim_drafts.rs`) -- can send, or store a result made from, an original whose deletion was requested while their call ran, because each still builds `TopicSnapshotGuard::approval_only(..)` with no deletion roots. A5-style acceptance of a call after a request (a provider call, a new derived body, a result event or a receipt) would break A3/DEL-05. The same 8.28 item left open whether an operating path produces an answer with no recorded provenance (`untraced`), which no fence can judge.

**Approach:** Trace each service's model input to its generation path and record, per service, whether text of an original can reach the prompt directly or through an earlier output. Reproduce every reachable case with a test that fails on the current code before any product change; for a case already blocked, keep the test as passing evidence; for a service whose prompt cannot carry original-derived text, record the refutation with the input construction and production path. Fix only what a failing test shows, by reusing 8.28's `deletion_position`/`deletion_roots` guard and withheld checks on the admission and result commits.

## Boundaries & Constraints

**Always:**
- Failing-first: a reachable case gets a test that fails on the current code before the fix; a concern that does not reproduce is recorded `refuted` with code or observed evidence, never dropped.
- Only the originals of the actual input are fenced: a request already committed before the send is excluded from the input; the guard names only roots of the earlier outputs the prompt really carries. A request ahead of admission means no provider call and no charge; after admission the charging rule is unchanged but no new derived body, result event or success receipt is stored.
- The refusal is the existing `Conflict`/`CallConflict`; it carries no material id and no deletion fact. Memory, Turso and PostgreSQL give the same result for the same order. An unrelated material's deletion, or a plain revision of a hidden root, never fails a call or commit.
- For `untraced` answers (no recorded provenance): trace the generation and replay paths; where an operating path can produce one, a failing test first and a call that would send or store it is refused as if it rested on a requested original; where none exists, record why each operating path guarantees provenance, apart from test data.

**Never:**
- No schema, migration, wire or event change; no change to deletion request/erase/confirm, to what `AiImpact` shows a reader, or to the private question and summary. Do not start another ticket.
- Do not pin hidden material streams in `expected_versions`.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Request at `ModelWait` | a service whose prompt carries an original's text (title/body) or an earlier output resting on it; the request commits when the model wait is reported | provider never called, no events, no charge | `Conflict` |
| Request after the pre-send snapshot | commits after the last pre-send read, before admission | admission refused atomically, provider never called | `Conflict` |
| Request before the result commit | commits after the Recording snapshot, before the result commit | no new body, result event or success receipt | `CallConflict` (charged) |
| Unrelated / only revised hidden root | a material the input does not trace to is requested; a hidden root is only revised | call and commit succeed | none |
| Prompt cannot carry original-derived text | service input is made only of records outside the originals | call is not failed by the fence; refutation recorded | none |

</intent-contract>

## Code Map

- `crates/application/src/services/automatic_questions.rs` -- `run_step` (~l.1518-2300): prompt = topic title/purpose, perspective records (claims, invariants, disputes), earlier exchanges (`run_exchanges`), review notes (`step_notes`); pins `context_stream_versions_with_fold(.., history_materials)`; `call_model` slot at ~l.2011 and result guard at ~l.2148 are `approval_only`; outputs recorded through `decide_automatic_*_output`.
- `crates/application/src/services/breadth_depth.rs` -- `check_breadth_depth_with_progress`: prompt carries visible `allowed_materials` titles, perspective records, reasons, key questions; pins `context_stream_versions(&s1, owner, &material_ids)`; slots ~l.602 and ~l.763.
- `crates/application/src/services/wording_clarification.rs` -- `suggest_wording_clarification_with_progress`: prompt carries decision wording and premise claims; pins `clarification_stream_versions`; slots ~l.532 and ~l.711.
- `crates/application/src/services/claim_drafts.rs` -- `suggest_claim_draft_with_progress`: prompt carries pinned material bodies (`judge_source`: visible, not `ai_excluded`, pinned version); pins `context_stream_versions_with_fold(.., selected_ids)`; slots ~l.468 and ~l.658.
- `crates/application/src/services/ai_session.rs` (~l.440, ~l.675, ~l.1111-1473) -- 8.28's `provenance_roots` + `with_deletion_roots` + explicit `withholds` check: the pattern to reuse. `ai_impact.rs` `AiImpact::provenance_roots`/`evaluate_originals`; `ports/persistence.rs` `TopicSnapshotGuard`; backends: `testkit/commit_memory.rs`, `adapters/src/turso/commit.rs`, `adapters/src/pg/topic_store.rs`.
- `crates/application/tests/deletion_dependents.rs` -- `World`, `Landing`/`Window` (ModelWait, BeforeAdmission, BeforeCommit), `HiddenRoot`, `CountingModel`; new tests named `model_input_root_*` go here. Service fixtures to borrow from: `tests/{automatic_questions,breadth_depth,claim_drafts,wording_clarification}.rs`.
- `crates/application/src/testkit/conformance/persistence/model_admission_guard.rs` -- shared guard scenarios (`model_admission_conformance` on memory/Turso/PG).
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 8.28 (c) claim and the 8.36 section.
- Do not change: deletion request/erase services, wire, schema, the private question and summary.

## Tasks & Acceptance

Stage rule: do **Stage 1 only** (tests, no product change) until `## Implementation Notes` records the red/green run of every case; the orchestrator runs every compiler and test.

**Execution:**
- [ ] Stage 1: `crates/application/tests/deletion_dependents.rs` -- tests `model_input_root_*` for each of the four services, windows `ModelWait`, `BeforeAdmission`, `BeforeCommit`, visible and hidden roots, plus controls -- failing-first evidence or passing evidence per concern
- [ ] Stage 1: provenance guarantee -- a test (or recorded evidence) per operating path of the four services that a recorded output carries provenance (`untraced` is empty) -- ticket item 3
- [ ] Stage 2 (only what Stage 1 shows red): `services/{automatic_questions,breadth_depth,wording_clarification,claim_drafts}.rs`, `ai_impact.rs` -- roots of the carried outputs, `withholds` re-check before send and at Recording, `with_deletion_roots` on admission and result guards
- [ ] Stage 2: shared guard scenario in `model_admission_guard.rs` if a new guard shape is added (memory/Turso/PG)
- [ ] `deferred-work.md` -- 8.36 section, 8.28 (c) updated; docs only where a claim no longer matches

**Acceptance Criteria:**
- Given an original that a service's prompt carries (directly or through an earlier output), when its deletion is requested at `ModelWait` or after the pre-send snapshot, then the provider is not called, nothing is charged or stored, and the refusal names no material.
- Given the same request after admission and before the result commit, then no new body, result event or success receipt is stored and the call is the existing charged conflict.
- Given an unrelated material's request or a hidden root's plain revision, when any of the four calls runs, then it succeeds.
- Given a service whose prompt cannot carry original-derived text, then the plan records the input construction and production path that prove it.
- `cargo test -p ideapot-application --test deletion_dependents model_input_root` is run before and after; `cargo test -p ideapot-application --test persistence_conformance model_admission`, `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance model_admission` and `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance model_admission -- --include-ignored` pass; `cargo xtask verify` exits 0.

## Implementation Notes

- Stage 1 round 1 was written by a blocking child `omp -p` (read/edit/write/grep/glob; edit-only); the orchestrator ran `cargo fmt --all` and the first run (`RUST_LOG=warn RUST_BACKTRACE=0`, log `/tmp/b836/red-1.log`, product code unchanged): `cargo test -p ideapot-application --test deletion_dependents model_input_root` exit 0, 11 passed. Observed: claim-draft (selected original), breadth/depth (listed title) and automatic question (claim-cited readable original) already refuse a request in all three windows (their context streams are pinned by version): passing evidence. Hidden, unselected and unrelated originals fail none of the four calls: their text is in no prompt (refuted by input construction). Every operating path (first call of each service, automatic answer/review/next question) records provenance, none leaves an `untraced` turn.
- The one tie the round-1 test `..._a_revised_cited_original_reaches_a_wording_output_only_as_lineage` records on the current code: a wording clarification whose premise claim cites an original that was revised afterwards puts that original's revision event into `used_event_ids`, which `AiImpact` counts as a root (`deleted_originals` event ids) -- so a request for it at any window is *not* refused (`clarification_stream_versions` pins the topic, decision and premise claims, never the cited material) and the stored output is one `AiImpact` immediately withholds. The same applies to every service when the request already exists before the call: the claim records with the lineage event are still assembled, so the call is sent and charged and its output is rooted in a requested original. These are the cases the next round must make red.
- Stage 1 round 2 (child `omp -p`, tests only; `cargo fmt --all`, log `/tmp/b836/red-2.log`, product code unchanged): `cargo test -p ideapot-application --test deletion_dependents model_input_root` exit 101, 16 passed, 4 failed. Red (confirmed): `model_input_root_wording_a_revised_cited_original_requested_in_every_window_is_refused` (a request at ModelWait for a revised cited original is not refused: `Ok` instead of `Conflict`), and the three `..._requested_before_the_call_is_refused` tests for wording, breadth/depth and automatic question (the call is sent and charged, `Ok` instead of `Conflict`). Green (passing evidence): the revised-cited windows of breadth/depth and automatic (pinned streams), every unrevised/hidden/unrelated control, claim draft (selected original in every window; selecting a requested or unreadable original), and the provenance tests.
- Design decision after the red run (recorded here because it refines the Design Notes): for breadth/depth and automatic questions, whose prompt carries *every* claim record of the topic, a request that already exists before the call must not block the whole service for the topic because one claim cites a revised, requested original. The record whose lineage event belongs to a requested original is *excluded* from the prompt like a connector-derived record (withheld marker, no body referenced, no lineage event recorded), so the call is sent without it and its output has no root in the requested original; only a request that lands after the input was assembled refuses (`Conflict` before admission, atomic fence, `CallConflict` at the result). Wording clarification keeps `premises_sendable`'s precedent (a premise that cannot be sent refuses the whole request, "never sent in part") and refuses with `Conflict`, which tells nothing of the deletion. The round-2 tests for breadth/depth and automatic "requested before the call" asserted a refusal; they are rewritten to this decision (call answered, record excluded, output has no root) -- the failure they showed (an output rooted in a requested original) is the same concern.

- Trim after the first review pass (orchestrator): the root fence of claim drafts, breadth/depth and automatic questions (`input_roots` check on three snapshots, `with_deletion_roots` on both commits, the union of `provenance_roots` of the carried outputs) was removed again. No red test needed it: their roots are the originals whose streams the call already pins by version (selected bodies, listed titles, claim-cited readable originals, the history's materials), which the tests prove blocked in every window, and a root the owner cannot read is unreachable for them (see `deferred-work.md` 8.36). What stays: for breadth/depth and automatic questions the exclusion of a record whose lineage rests on a requested original (`perspectives_unrequested`), for wording clarification the three root checks and the atomic fence (the case that no pin covers). `claim_drafts.rs` is back to its baseline content.
- Stage 2 (child `omp -p`, edit-only; orchestrator ran `cargo fmt --all`): `ai_impact.rs` (`AiImpact::input_roots`, `any_requested`), `context_assembler.rs` (`perspectives_inner(.., exclude_requested)`, `perspectives_unrequested`, `lineage_requested`; `perspectives`/`perspectives_with_fold` keep today's behavior), and in `automatic_questions.rs`, `breadth_depth.rs`, `wording_clarification.rs`, `claim_drafts.rs` the three checks of the Design Notes (`any_requested` on the first snapshot, the pre-send snapshot and the Recording snapshot; admission and result guards carry `with_deletion_roots`). Tests: the breadth/depth and automatic "requested before the call" tests were rewritten to the exclusion decision; one assertion was too strong (a breadth check lists every other readable title, so its output has *other* roots) and was narrowed to "the requested original is no root". Runs (`RUST_LOG=warn RUST_BACKTRACE=0`): `cargo test -p ideapot-application --test deletion_dependents` exit 0, 59 passed (`/tmp/b836/green-1.log` showed the one narrowed assertion red first); the neighbouring suites `automatic_questions breadth_depth claim_drafts wording_clarification ai_session objection_impact deletion_progress deletion_completion persistence_conformance claim_draft_adoption` exit 0 (`/tmp/b836/green-2.log`). Mutation check: `with_deletion_roots` made a no-op (restored from a copy) fails `model_input_root_wording_a_revised_cited_original_requested_in_every_window_is_refused` (exit 101, `/tmp/b836/mut-1.log`): the atomic fence is what stops the BeforeAdmission and BeforeCommit windows of wording. `model_admission` conformance exit 0 on memory (1 passed), Turso (1 passed, 11 s) and PostgreSQL (`--include-ignored`, 1 passed, 62 s).

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 27 findings — high 0, medium 5, low 18, false 4, maybe-false 0
- reviewer note: four lenses ran as blocking child `omp -p` processes (read-only; prompts from the step file, outputs `/tmp/b836/rev-*.out`), launched in one message over `/tmp/b836/diff.patch` (the tracked diff; the plan was the claims file).
- findings:
  - blind 1 `[false]` `[reject]` `any_requested` ignores whether a request is still pending — `MaterialRefs::deletion` is set once from the request event and never cleared (`workbench.rs` fold), so no request can be cancelled; `deleted_originals` and the raw scan agree.
  - blind 2 `[false]` `[reject]` `lineage_requested` gates on a predicate wider than a request — `text_blocked()` is exactly `self.deletion.is_some()` (`workbench.rs`), withdrawal and access loss are separate predicates.
  - blind 3 `[low]` `[reject]` the refusal is a bare `Conflict` a caller reads as "retry" — it is the contract of 8.28 (no deletion fact, no material id on a refusal); a distinct error would tell the caller which material class changed.
  - blind 4 `[low]` `[patch]` the services treat the same situation differently without saying why — the policy (exclude the record for breadth/depth and automatic questions, refuse the whole call for wording per `premises_sendable`'s "never sent in part", the selected-original `Denied` for claim drafts) is written in `deferred-work.md` 8.36.
  - blind 5 `[low]` `[reject]` `input_roots` folds the snapshot again and `any_requested` rescans events at each checkpoint — one fold and three linear scans per wording call, next to the four snapshot reads and folds the call already does; passing the caller's fold adds a parameter that could disagree with the snapshot.
  - blind 6 `[low]` `[reject]` a bare `true` in `deleted_originals(.., true)` — the parameter is named `all_originals` in its signature and doc, and the call mirrors `provenance_roots`.
  - blind 7 `[medium]` `[patch]` no test of the dispute branch of `perspectives_inner` or of the automatic answer path with a request in a window — both added (see edge 4/5); direct unit tests of `input_roots`/`any_requested` rejected: the wording window tests and the `with_deletion_roots` mutation exercise them through the caller.
  - blind 8 `[low]` `[reject]` `control_count` can drift from `not_fenced` and each control rebuilds a world — test-only, 0.03 s, and the drift fails loudly (a control that does not land trips `fired == 1`).
  - blind 9 `[low]` `[patch]` the claim-draft up-front test asserted only `is_err()` — now `Err(Denied)`, the refusal `judge_source` gives an excluded original.
  - blind 10 `[low]` `[reject]` repeated full paths, an opaque "(8.36)" in a banner comment, `is_none_or` needing a recent toolchain — style only; `is_none_or` already compiles in this workspace's toolchain and is used in `ai_impact.rs`.
  - edge 1 `[low]` `[reject]` wording stays refused while a premise's cited, revised original is requested (the premise must be dropped instead of failing the call) — dropping one premise silently would let the model rewrite a decision with a premise missing, which `premises_sendable` ("never sent in part") rules out; the user's way out is to unlink the premise; recorded in `deferred-work.md` 8.36 (a).
  - edge 2 `[false]` `[reject]` automatic steps return `Conflict` forever when a history output rests on a requested original — a history output that is withheld is already left out of `earlier`/`history_outputs` (`history_withheld`), and the history-roots check this finding refers to is removed from the final diff.
  - edge 3 `[low]` `[reject]` `input_roots` should take the caller's fold — same as blind 5.
  - edge 4 `[medium]` `[patch]` the history roots of the automatic answer steps are never exercised by a request — `model_input_root_automatic_answer_step_*` (three windows plus a control) added; the union itself was then removed (not discriminable by a test: the roots are pinned originals).
  - edge 5 `[medium]` `[patch]` the dispute branch of `perspectives_inner` is untested — fixtures with a `Disputes` relation for breadth/depth and automatic questions, assertion that no dispute event is in `used_event_ids` and a control that it is before the request; mutation of the branch fails both tests (`/tmp/b836/mut-2.log`).
  - edge 6 `[low]` `[patch]` same as blind 9.
  - edge 7 `[low]` `[reject]` the claim "an already requested input is excluded" is met only for two services — same as edge 1; claim drafts exclude it too (`Denied`).
  - edge 8 `[low]` `[patch]` no `deferred-work.md` hunk in the diff — the 8.36 section is written and 8.28 (c) corrected.
  - gap 1 `[medium]` `[patch]` same root cause as edge 4 (answer-step windows) — tests added.
  - gap 2 `[medium]` `[patch]` same root cause as edge 5 (dispute branch) — tests added.
  - gap other `[low]` `[patch]` same as blind 9.
  - intent 1 `[low]` `[reject]` backend uniformity is not exercised at the adapter surface — no adapter or guard code changed; the three `model_admission` runs (memory, Turso, PostgreSQL `--include-ignored`) and the shared `deletion_root_fence` scenario cover the guard the wording call uses; service-level race tests are memory-only like every service test of this repository.
  - intent 2 `[low]` `[reject]` an up-front refusal could leak a deletion fact — the refusal is the same `Conflict` that a changed pinned stream gives today, and wording's roots are readable originals only.
  - intent 3 `[low]` `[reject]` exclusion for two services and refusal for wording is a choice the intent does not state — recorded in the plan (Implementation Notes: design decision) and `deferred-work.md`; the intent's "exclude inputs requested before the send" is the exclusion, "no provider call, no charge" the race.
  - intent 4 `[false]` `[reject]` no failing-first evidence — `/tmp/b836/red-1.log` (11 passed, nothing reproduced) and `/tmp/b836/red-2.log` (4 failed) before any product change, recorded in Implementation Notes.
  - intent 5 `[low]` `[patch]` untraced evidence is testkit-only — the production-path argument (five generators write `EvidenceUsed` in the batch with the answer; memory/PG/Turso projections join it by output id; replay re-applies events) is in `deferred-work.md` 8.36 and these notes.
  - intent 6 `[low]` `[patch]` same as blind 9.

## Design Notes

- Final shape (supersedes the uniform fence of the first draft): only wording clarification carries the root checks and the atomic fence, because it is the one service whose recorded roots no stream pin covers; breadth/depth and automatic questions exclude a record whose lineage rests on a requested original; claim drafts needed nothing.
- Roots of a call = materials whose content ids or stream event ids the call's own recorded input (`used_content`, `used_event_ids`, claim-draft pins) names, over every material of the topic (new `AiImpact::input_roots`, same matching as `deleted_originals(all)`), plus `provenance_roots` of the earlier outputs a prompt carries (automatic: the history outputs; the other three carry none). The refusal is the existing `Conflict` before admission and `CallConflict` after: (1) a root whose deletion was already requested in the refreshed pre-send snapshot refuses before the provider (uncharged); (2) the admission guard and the result guard carry `with_deletion_roots(position of that snapshot, roots)`; (3) at Recording a requested root refuses the result commit (charged). Reuse the 8.28 shapes in `ai_session.rs` (`with_deletion_roots`, explicit check). An original the input does not name, or only a plain revision of a hidden root, trips nothing.

## Verification

**Commands (A8; `RUST_LOG=warn RUST_BACKTRACE=0`; logs under run-owned `/tmp/b836`):**
- `cargo test -p ideapot-application --test deletion_dependents model_input_root` -- before and after (the 8.28 `hidden_root` tests run in the same binary)
- `cargo test -p ideapot-application --test persistence_conformance model_admission`; `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance model_admission`; `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance model_admission -- --include-ignored`
- `cargo fmt --all -- --check`, `cargo clippy -p ideapot-application -p ideapot-adapters --features pg,turso --tests -- -D warnings`, `cargo xtask verify`
- `uv run _bmad/method/scripts/tickets.py --project-root . status epic-audit-and-deletion` -- `problems` empty

## Auto Run Result

- **Status:** done, route full (blocking child `omp -p` implementers: Stage 1 tests in two rounds, Stage 2 product change, one test-patch round; read/edit/write/grep/glob only), review thorough (four blocking child `omp -p` lenses, read-only).
- **Summary:** each of the four services was traced from its model input to its generation path and every reachable case run in the three race windows and with the request already present. Claim drafts, breadth/depth titles and automatic questions' claim-cited originals were already blocked (their original streams are pinned by version): passing evidence. Hidden or unselected originals are in no prompt and fail no call (refuted by input construction). Two defects reproduced and were fixed: (1) a wording clarification whose premise cites a revised original recorded that original's revision event, so its output was rooted in the original, yet no pin covered it: a request at any window was not refused and a request already present did not stop the call -- it now checks the call's own roots on three snapshots and carries the 8.28 `with_deletion_roots` on admission and result commits (`Conflict`/`CallConflict`, no provider call before admission); (2) breadth/depth and automatic questions put such a claim record (lineage event of a requested original) into the prompt after the request, rooting the output in it -- those records are now excluded like connector-derived ones. Untraced answers: no operating path produces one (all generators write `EvidenceUsed` in the answer's batch; all three projections join it).
- **Files changed:** `crates/application/src/services/{ai_impact,context_assembler,breadth_depth,automatic_questions,wording_clarification}.rs`, test `crates/application/tests/deletion_dependents.rs` (`model_input_root_*`, 24 tests), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (8.36 section, 8.28 (c)), this plan.
- **Per concern:** wording lineage root (windows and up-front): confirmed and fixed (red `/tmp/b836/red-2.log`); breadth/depth and automatic lineage record after a request: confirmed and fixed; claim draft selected original: refuted/already blocked; breadth/depth listed titles and automatic claim-cited originals in the race windows: already blocked; hidden roots through carried outputs: refuted by construction; untraced production paths: refuted.
- **Review breakdown:** 27 findings in the log — patches applied 12 rows (medium, 2 root causes: the dispute branch and the automatic answer-step tests; low: the pinned claim-draft error, docs rows), rejected 15 rows with reasons in the log (4 `false`); deferred 1 (the private question's already-requested lineage case, out of the ticket's scope). `followup_review_recommended: true`: two distinct medium entries were patched and no lens re-read the patched tests or the trim that removed three redundant fences.
- **Verification (`RUST_LOG=warn RUST_BACKTRACE=0`, inherited `CARGO_TARGET_DIR`, logs under `/tmp/b836`):** before: `cargo test -p ideapot-application --test deletion_dependents model_input_root` exit 0 (11 passed, nothing reproduced; `red-1.log`), then exit 101 (16 passed, 4 failed; `red-2.log`); after: `cargo test -p ideapot-application --test deletion_dependents` exit 0 (63 passed; `green-4.log`) plus `automatic_questions breadth_depth claim_drafts wording_clarification ai_session objection_impact deletion_progress deletion_completion persistence_conformance claim_draft_adoption` exit 0; `cargo test -p ideapot-application --test persistence_conformance model_admission` exit 0 (1 passed), `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance model_admission` exit 0 (1 passed), `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance model_admission -- --include-ignored` exit 0 (1 passed); `cargo fmt --all -- --check` exit 0; `cargo clippy -p ideapot-application -p ideapot-adapters --features pg,turso --tests -- -D warnings` exit 0; `cargo xtask verify` exit 0 (239 s, "ALL GUARDS PASSED", `xtask-1.log`); `tickets.py status epic-audit-and-deletion` problems null. Mutations (each reverted): `with_deletion_roots` no-op fails the wording window test (`mut-1.log`); the dispute branch of `lineage_requested` disabled fails two tests (`mut-2.log`).
- **Residual risks:** the private question still sends lineage records of an already-requested original (deferred, low unverified); wording stays refused while its premise cites a revised, requested original; the new service race tests run on the memory store only (the Turso/PG guard is covered by the shared `model_admission` scenario); the 11 `hidden_root` tests of 8.28 ran as part of the 63 in `deletion_dependents` after the trim.

