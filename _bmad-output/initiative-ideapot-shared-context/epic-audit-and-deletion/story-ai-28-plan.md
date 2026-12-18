---
title: '8.28 보이지 않는 원자료의 삭제도 AI 전송과 결과 저장을 막는다'
type: 'bugfix'
ticket: '28'
created: '2026-12-18'
status: 'done'
baseline_revision: 'cf4ad682e215485e8e5f8babce8bfbcdda3f7f6e'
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
      A sent answer with no recorded provenance (`untraced`) has no provenance root, so the deletion-root fence cannot refuse a call that sends it.
    evidence: |-
      `AiImpact::evaluate` puts an output with no `provenance` and no recorded input tying it to an original into `untraced`: neither known to rest on a requested original nor known to be free of one. Such a turn can still be assembled into a private question; this predates 8.28 and the ticket traces only recorded inputs.
    location: >-
      crates/application/src/services/ai_impact.rs:AiImpact::provenance_roots
    severity: low
  - summary: >-
      The other model-call services (automatic questions, breadth/depth, wording clarification, claim drafts) still guard admission and commit with `approval_only` and no deletion roots.
    evidence: |-
      `call_model` slots in `automatic_questions.rs`, `breadth_depth.rs`, `claim_drafts.rs` and `wording_clarification.rs` build `TopicSnapshotGuard::approval_only(..)`; whether each sends earlier answers that rest on a root its owner cannot read was not traced. The ticket scopes the fence to the private question and the share summary.
    location: >-
      crates/application/src/services/{automatic_questions,breadth_depth,claim_drafts,wording_clarification}.rs
    severity: low
---

<intent-contract>

## Intent

**Problem:** A private question and a share summary pin only the *visible* streams of their inputs (`private_context_stream_versions` / `context_stream_versions`, `TopicSnapshotGuard::approval_only`). An owner can hold an old turn whose recorded inputs (`used_content`, `used_event_ids`) are the text of a material the owner cannot read (registrant-only, or a share that stopped). That material is in no pinned stream, so a deletion request for it that lands while the prompt is waiting to be sent (`ModelWait`), or after the summary's last snapshot and before its result commit, changes nothing the checks compare: the question still sends the old answer to the provider, and the summary still commits a new stored copy after the removal pass (A3, DEL-05).

**Approach:** Fence the *actual provenance roots* of the outputs a call uses, independently of who can see them. The roots are the materials whose stored text or events the used turns (and the outputs those rest on) recorded as inputs. Before the provider is entered, and before the result is committed, a deletion request for one of those roots refuses the call (`Conflict`, charged after admission): a re-evaluated `AiImpact` that withholds a used turn is checked explicitly, and an atomic `TopicSnapshotGuard` deletion-root fence trips for a `MaterialDeletionRequested` of a root committed after the position the check was made at. Nothing else trips it: no event of an unrelated material, no revision of a root, and the refusal names no identifier.

## Boundaries & Constraints

**Always:**
- The fence names only roots the used turns actually trace to (a root that is a requested original is already withheld; a root not yet requested is what the fence adds). The refusal is the existing `Conflict`/`CallConflict`; it carries no material id, title or deletion fact, and a hidden root's *revision* or an unrelated material's request/revision never fails a normal call or commit.
- The atomic fence is part of the existing commit guard (one `TopicSnapshotGuard` per batch) and is checked under the same ordering barrier on memory, Turso and PostgreSQL, after the expected-version check and before writes.
- A call whose used turns have no root (no recorded provenance, or inputs that name no material) behaves exactly as before.
- The summary keeps its existing withheld/`CallConflict` behavior for a deletion that lands during the model call; a question gets the same.

**Never:**
- No schema, migration, wire or event change. No change to other AI commands (automatic questions, breadth/depth, wording, claim drafts, expert), to deletion request/erase/confirm, or to what `AiImpact` shows a reader.
- Do not pin hidden material streams in `expected_versions` (it would conflict on any revision of a hidden material and tell its owner's peer about it).
- Do not start 8.29-8.34. A finding that does not reproduce is recorded refuted with the observed call/commit record and the code is not changed for it.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Question, deletion at `ModelWait` | owner holds an answer whose recorded input is a material only another member can read; the member requests its deletion when the model wait is reported | provider never called; no events, no budget charged | `Conflict` |
| Question, deletion after the pre-send check | the request commits after the pre-send snapshot, before admission commit | admission refused atomically; provider never called | `Conflict` |
| Question, deletion during the model call | request commits while the provider runs | answer not stored (existing charged conflict) | `CallConflict` |
| Summary, deletion before the result commit | request commits after the Recording snapshot and the final approval read, before the commit | commit refused: no summary body, no `SummaryComposed`, no receipt | `CallConflict` |
| Unrelated private material | a material no used turn traces to is revised or requested | call and commit succeed | none |
| Root revised, not requested | the root material gets a revision during the call | no conflict from this fence | none |
| No provenance roots | used turns carry no material input | unchanged behavior | none |

</intent-contract>

## Code Map

- `crates/application/src/services/ai_session.rs` -- `ask_question_with_progress` (~l.300-770): `view.turns.retain(..)` leaves the turns sent; `history_materials`/`context_versions` pin visible streams only; pre-send block after `progress.entered(ModelWait)` (`refreshed_snapshot`, `refreshed_workbench`, `topic_guard` closure, `call_model`); the `receipt` async block re-reads `refreshed_workbench` at Recording and commits with `topic_guard(result_approval_position)`. `compose_summary_with_progress` (~l.960-1500): `snapshot`, `impact`, `turns`; pre-send `refresh` + `refresh_impact.withholds`; `call_model` with `approval_only`; Recording `refreshed` + `commit.commit` with `approval_only(result_approval_position)`.
- `crates/application/src/services/ai_impact.rs` -- `AiImpact::evaluate` computes `deletion_derived` (output -> roots) only for originals whose deletion was requested (`deleted_originals`, skip `refs.deletion.is_none()`), including roots inherited through `Dependencies.outputs`. Reuse that machinery: factor `evaluate` into an inner function taking `all_originals: bool`; add `pub fn provenance_roots(viewer, snapshot, session, outputs: &[Uuid]) -> BTreeSet<Uuid>` that runs it over *every* material of the topic and returns the union of `deletion_derived[output]` for `outputs`. Plain `evaluate` stays byte-for-byte equivalent for presentation.
- `crates/application/src/ports/persistence.rs` -- `TopicSnapshotGuard` (l.103-227): add `deletion_position: Option<LedgerPosition>` and `deletion_roots: BTreeSet<Uuid>` (default none/empty in every constructor), `with_deletion_roots(self, position, roots) -> Self` (empty roots leaves the guard unchanged) and `matches_deletion_request(&DomainEvent) -> bool` (`MaterialDeletionRequested` of `topic_id` with `material_id` in the roots). Beside `matches_material_grant`.
- Backends, checked next to `approval_tripped`: `crates/adapters/src/pg/topic_store.rs` (~l.598-625), `crates/adapters/src/turso/commit.rs` (~l.458-485), `crates/application/src/testkit/commit_memory.rs` (~l.358-378). PG/Turso: select `event_type = 'MaterialDeletionRequested'` rows with `sequence_number >` the deletion position, decode with `decode_recorded_row` / `ledger::decode` exactly like the `MaterialGrants` branch, and match with `guard.matches_deletion_request`. Skip the query when the roots are empty.
- Tests: `crates/application/tests/deletion_dependents.rs` (`World`, `Session::turn`/`summary`, `used(..)`, `CountingModel`, `RequestingModel`, `RequestingReads`, `ports()`, `summarize()`; the fixture in `a_request_that_lands_during_the_model_call_wins_over_the_summary` is the hidden-root session). `JobProgress` (`ports/progress.rs`) is the hook for `ModelWait`; the summary commit window can be hooked by wrapping `ports.ids` (`output` id is drawn after the final approval read) or `ports.reader::current_data_processing` (its last call precedes the commit). Shared guard scenario: `crates/application/src/testkit/conformance/persistence/model_admission_guard.rs` (runs for memory, Turso, PostgreSQL via `persistence_conformance`, `turso_persistence_conformance`, `pg_persistence_conformance`).
- Docs/records: `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (8.3/8.11/8.24 sections: fix any claim that the pinned visible streams alone fence a model call; add the 8.28 section); grep `docs/` for the same claim.
- Do not change: `deletion_*` services, wire, adapters other than the three guard sites, other AI services.

## Tasks & Acceptance

Stage rule: do **Stage 1 only** (tests, no production change) until `## Implementation Notes` records the red run; the orchestrator runs every compiler and test. Stage 2 follows.

**Execution:**
- [ ] Stage 1: `crates/application/tests/deletion_dependents.rs` -- tests whose names contain `hidden_root`: (1) real `ask_question_with_progress`, hidden-root turn, a `JobProgress` that requests the deletion at `ModelWait`: `Conflict`, provider calls 0, event count unchanged; (2) real `compose_summary_with_progress`, deletion after the Recording snapshot and final approval read, before the commit: `CallConflict`, no summary on the view, no summary content row read; (3) a deletion requested after the pre-send snapshot and before admission is refused atomically (question, wrapped reads or ids); (4) control: an unrelated private material requested/revised at the same points and a root that is only revised do not fail the call, and the same fixtures without any request answer normally. Expect (1)-(3) red on current code; record per-finding observed behavior (a non-reproducing one is recorded refuted, not fixed).
- [ ] Stage 1: `model_admission_guard.rs` -- shared scenario `deletion_root_fence`: commit with a deletion-root guard conflicts when a `MaterialDeletionRequested` for a root committed after the position, passes for one at/before the position, for an unrelated material, and with empty roots.
- [ ] Stage 2: `persistence.rs`, `commit_memory.rs`, `pg/topic_store.rs`, `turso/commit.rs` -- the guard field/methods and the three checks.
- [ ] Stage 2: `ai_impact.rs`, `ai_session.rs` -- `provenance_roots`; question: roots from the retained turns, explicit `withholds` check on the refreshed snapshot before send and at Recording, deletion fence on the admission and result guards at the refreshed snapshot's `access.authorization_position`; summary: roots from the selected turns, the fence on admission and result guards.
- [ ] Stage 2: `deferred-work.md`, docs -- fix claims that no longer match, add the 8.28 section.

**Acceptance Criteria:**
- Given a hidden-root turn and a deletion request at `ModelWait`, when the private question runs, then the provider is never called and nothing is recorded or charged.
- Given a summary whose selected hidden-root turn is requested for deletion after its last snapshot and before the result commit, when it commits, then the commit is refused and no summary body, event or receipt exists.
- Given a material no used turn traces to (requested, revised or private), or a root that is only revised, when the same calls run, then they succeed.
- `cargo test -p ideapot-application --test deletion_dependents hidden_root` fails (1)-(3) on the pre-change code and passes after; `cargo xtask verify` exits 0.

## Implementation Notes

Stage 1 was written by a blocking child `omp -p` (read/edit/write/grep/glob). The orchestrator ran `cargo fmt --all`, then the red run (`RUST_LOG=warn`, log `/tmp/b828/red-1.log`, production code unchanged; the shared guard scenario in `model_admission_guard.rs` was held back for that run because it names the Stage 2 guard API): `cargo test -p ideapot-application --test deletion_dependents hidden_root` exit 101, 3 passed, 6 failed. Per finding: DEL-05/A3 reproduce. Question with a deletion at `ModelWait`: the provider is called and the answer stored (`Ok`, expected `Conflict`); after the pre-send snapshot: admitted and answered; during the model call: stored (the question has no Recording-time withheld check, unlike the summary, so the matrix row "existing charged conflict" holds only for the summary); summary with the deletion between the final approval read and the commit: committed (`Ok`, expected `CallConflict`); summary after the pre-send snapshot: admitted, conflicts only at Recording and is charged (`CallConflict`, expected the atomic admission `Conflict`). Green on current code: the summary deletion at `ModelWait` (its existing pre-send `withholds` check), the nothing-requested control and the unrelated/only-revised control. None refuted.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 25 findings (blind 12, edge 5, verification-gap 1 + 2 other, intent-alignment 5) — high 0, medium 5, low 13, false 7, maybe-false 0
- reviewer note: four lenses ran as blocking child `omp -p` processes (read/grep/glob only, context-free; prompts from the step file, outputs `/tmp/b828/rev-*.out`), launched in one message; `/tmp/b828/diff.patch` held the tracked diff (the plan, the claims file, was not in it).
- findings:
  - `[medium]` `[patch]` blind 1 / blind 3 / edge 1 (the PG and Turso deletion query read every topic's `MaterialDeletionRequested` rows after the position and decoded each, so an undecodable row of another topic would abort this topic's commit and the cost grew with ledger-wide requests): both queries now filter by `topic_id` in SQL exactly as the approval query does (`metadata->'event'->>'topic_id'`, `json_extract(metadata,'$.event.topic_id')`); `matches_deletion_request` still judges the decoded event. PG and Turso conformance re-run green.
  - `[medium]` `[patch]` blind 7 / verification-gap 1 (the objection question builds `material_grants(..).with_approval(..)` plus the roots, but every new test used `approval_only` and `objection_id: None`): `deletion_root_fence` now also runs each of its seven cases on a `material_grants`-scope guard (memory, Turso, PostgreSQL), and the new `hidden_root_a_deletion_stops_a_question_that_selects_an_objection` drives a real selected-objection question through `ModelWait`, before admission and before the commit (control without a request answers). Mutation check (the fence made a no-op in `with_deletion_roots`) fails five `hidden_root` tests including this one.
  - `[low]` `[patch]` edge 4 (no test for "no provenance roots: unchanged behavior"): new `hidden_root_a_turn_that_names_no_material_is_fenced_by_no_request` (a turn with `used(vec![])`, an unrelated deletion in each window, question and summary both succeed).
  - `[low]` `[reject]` blind 2 (no index for the new query): the approval and `ItemShared` guard queries have the same `event_type` + `sequence_number >` shape and cost class; the topic filter bounds the decode work, and an index is a migration the ticket excludes.
  - `[low]` `[reject]` blind 4 (the long PG `SELECT` list repeats the `MaterialGrants` branch): the repetition is the existing local pattern for decoding a recorded row; a shared constant across two files is a refactor with no behavior.
  - `[false]` `[reject]` blind 5 / intent 4 (is `authorization_position` the ledger head of the snapshot?): the PG snapshot selects `COALESCE(MAX(sequence_number),0)` with its events, Turso reads `ledger_head` in the same read, the memory store takes both under one lock, and the existing `MaterialGrants` guard already relies on it; the `hidden_root` windows (a request after the snapshot) refuse while a request before it is refused by the explicit check.
  - `[low]` `[reject]` blind 6 (`material_version` ignored, request in the same batch): the doc says a *revision* of a root never trips the guard (a revision is not a deletion event); the version in a request is not the fence's concern, and a request inside the guarded batch cannot be produced by the AI services.
  - `[low]` `[reject]` blind 8a / edge 5 (windows pinned to the 2nd/3rd snapshot read): every window test asserts the request fired exactly once and the control without a request answers, so a moved read fails loudly rather than passing without the window.
  - `[false]` `[reject]` blind 8b (a golden transcript needs regenerating): the conformance transcript is not compared to a stored golden; the three runners pass.
  - `[low]` `[reject]` blind 9 (boolean mode on `deleted_originals`/`evaluate_originals`): one private helper with two callers; an enum would not change what a caller can do.
  - `[low]` `[reject]` blind 10 (`provenance_roots` builds a whole `AiImpact`): one evaluation per call, the same order of cost as the evaluation the call already makes; a separate walk would duplicate the withheld-inheritance loops this reuses on purpose.
  - `[false]` `[reject]` blind 11 / intent 3 (summary has no service-level `withholds` re-check): it already had the pre-send and Recording `withholds` checks (unchanged context lines in the diff); the diff adds the atomic fence beside them.
  - `[low]` `[defer]` edge 2 (a sent turn with no recorded provenance has no root): such an output is `untraced` — neither known to rest on nor free of an original — and being sent in a prompt is pre-existing behavior outside this ticket; recorded in `deferred` and the 8.28 section of `deferred-work.md`.
  - `[false]` `[reject]` edge 3 (topic mismatch makes `provenance_roots` empty): the caller passes the snapshot it read for the session's own topic; the same `Self::default()` branch already protects `evaluate`.
  - `[low]` `[reject]` verification-gap other 1 (PG half only runs under `--include-ignored`): the PG conformance is the repository's existing arrangement and was run (`--include-ignored`, 8 passed) after the final query change.
  - `[low]` `[defer]` verification-gap other 2 (other `call_model` sites use `approval_only`): automatic questions, breadth/depth, wording and claim-draft calls are outside the ticket's question-and-summary scope; recorded in `deferred` and `deferred-work.md`.
  - `[false]` `[reject]` intent 1 (no evidence of failing-first order): the red run before any production change is recorded in `## Implementation Notes` with its log `/tmp/b828/red-1.log`; both findings reproduced, none refuted.
  - `[low]` `[reject]` intent 2 (no test that the refusal reveals nothing): the refusal is the existing generic `Conflict`/`CallConflict`, identical to every other conflict of these calls (the summary's existing withheld refusal is the same value), carries no id, and the roots live only in the in-process guard.
  - `[low]` `[reject]` intent 5 (controls miss a visible-material deletion and an already-requested non-root): a visible material's request is pinned by the existing visible-stream versions and covered by the existing tests; an already-requested root is withheld before the call by the existing path.

## Auto Run Result

- **Status:** done, route full (blocking child `omp -p` implementers: Stage 1 tests, Stage 2 fix, one test-patch round; read/edit/write/grep/glob only), review thorough (four blocking child `omp -p` lenses, read-only).
- **Summary:** a private question and a share summary now fence the actual provenance roots of the answers they use, whoever can read those originals. `AiImpact::provenance_roots` names the materials the used turns recorded as inputs; the question refuses (`Conflict`) when a refreshed `AiImpact` withholds a sent turn before the provider is entered and again before its result commit (`CallConflict`); and an atomic `TopicSnapshotGuard` deletion-root fence (`deletion_position`, `deletion_roots`, `with_deletion_roots`, `matches_deletion_request`), checked on memory, Turso and PostgreSQL beside the approval check, refuses the admission and result commits when a `MaterialDeletionRequested` of a root landed after the snapshot position. A root's revision, an unrelated material's request or revision, and another topic's request never trip it; the refusal is the existing generic conflict.
- **Files changed:** `crates/application/src/ports/persistence.rs`, `services/{ai_impact,ai_session}.rs`, `testkit/commit_memory.rs`, `crates/adapters/src/{pg/topic_store,turso/commit}.rs`, tests `crates/application/tests/deletion_dependents.rs` (eleven `hidden_root_*` tests) and the shared scenario `deletion_root_fence` in `testkit/conformance/persistence/model_admission_guard.rs` (memory, Turso, PostgreSQL), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (8.28 section), this plan.
- **Per finding:** A3 and DEL-05 confirmed and fixed (red run `/tmp/b828/red-1.log`: question with a deletion at `ModelWait` called the provider and stored the answer; summary with a deletion after the final approval read committed; the question had no Recording-time check; admission after the pre-send snapshot succeeded). The summary deletion at `ModelWait` already conflicted on the existing pre-send check and stays green.
- **Review breakdown:** 25 findings in 19 log rows — patches applied 3 rows (medium: topic filter on the PG/Turso query; medium: the `material_grants`-scope guard variants and the objection-question test; low: the no-roots control), deferred 2 (low: untraced outputs have no root; other model-call services), rejected 14 rows with reasons in the log (7 `false`); follow-up review recommended: false (no `high`, two medium root causes patched with tests and a mutation check).
- **Verification (`RUST_LOG=warn`, logs under `/tmp/b828`):** red before the fix: `cargo test -p ideapot-application --test deletion_dependents hidden_root` exit 101 (3 passed, 6 failed). After the patches: the same command exit 0 (11 tests); `cargo test -p ideapot-application --test deletion_dependents --test persistence_conformance --test ai_session --test objection_impact --test deletion_progress --test deletion_completion` exit 0; `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` exit 0 (17 passed); `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --include-ignored` exit 0 (8 passed); `cargo fmt --all -- --check` and `cargo clippy -p ideapot-application -p ideapot-adapters --features pg,turso --tests -- -D warnings` exit 0; `cargo xtask verify` exit 0 (`ALL GUARDS PASSED`). Mutation check (temporary, reverted): making `with_deletion_roots` a no-op fails five `hidden_root` tests.
- **Residual risks:** the fence covers only recorded provenance (an `untraced` legacy answer has no root) and only the private question and the share summary; the PG/Turso guard decodes the topic's `MaterialDeletionRequested` rows after the position on each guarded commit that names roots; a root deleted-and-erased before the position is the existing withheld path, not this fence.

## Design Notes

The fence is a commit-guard component, not a stream pin, because the deletion request lands on the *material's* stream, which the owner may not see: pinning it would also trip on every revision of a hidden material. The guard compares only `MaterialDeletionRequested` events of the named roots after a ledger position, so a refusal depends on a fact the caller already holds the right to be refused by (their own output rests on it), and an unrelated or merely revised material never trips it. The position is the `authorization_position` of the snapshot whose `withholds` verdict was taken, so the explicit check covers everything up to it and the atomic fence everything after.

## Verification

**Commands (A8; `RUST_LOG=warn`; logs under run-owned `/tmp/b828`):**
- `cargo test -p ideapot-application --test deletion_dependents hidden_root` -- red before the fix, green after
- `cargo test -p ideapot-application --test deletion_dependents --test ai_session --test persistence_conformance --test deletion_progress` -- exit 0
- `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance` and `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance -- --include-ignored` -- exit 0
- `cargo fmt --all -- --check`, `cargo clippy -p ideapot-application -p ideapot-adapters --features pg,turso --tests -- -D warnings` -- exit 0
- `cargo xtask verify` -- exit 0
- `uv run _bmad/method/scripts/tickets.py --project-root . status epic-audit-and-deletion` -- `problems` empty
