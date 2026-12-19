---
title: '8.39 공유 요약에서 삭제 요청된 원자료에 의존하는 주장과 분쟁을 제외한다'
type: 'bugfix'
ticket: '39'
created: '2026-12-19'
status: 'done'
baseline_revision: '9a49b6efec1d273b2a89bafc1b6e4da1157f2e91'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-38-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-36-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** The share summary (`compose_summary_with_progress`) assembles its perspectives with `ContextAssembler::perspectives`, which keeps a claim (or dispute) record whose citation lineage rests on an original whose deletion was requested before the call: a later revision or withdrawal of that original puts the original's change event into the provider prompt and into the stored summary's `used_event_ids`. 8.36 closed this for breadth/depth and automatic questions and 8.38 for the private question; the summary is deferred item (b) of 8.38.

**Approach:** Reproduce with a test that fails on current code, then make the summary assemble its perspectives with the 8.36 exclusion (`perspectives_unrequested`, `lineage_requested`) so the record is withheld (existing withheld marker only) before any body is read. Separately verify that the user's own selected inputs (answers, materials) keep their existing refusal.

## Boundaries & Constraints

**Always:**
- Failing-first: the first AC's test fails on the current code before the product change; a path that does not reproduce is recorded `refuted` with code evidence.
- Reuse 8.36/8.38's `lineage_requested` through `perspectives_unrequested`; a claim or dispute is excluded when the lineage of either claim of it qualifies, before its body is read; the withheld marker is the existing one; no dispute text reaches the provider and no relation event lands in the summary's provenance.
- An unrelated perspective of the same summary is still sent and the summary is stored and readable; a plain citation alone (no later change event) hides no independent claim and refuses nothing.
- The selected answer is one unrelated to the original (no material selected). The control without a request keeps the claim in the real provider prompt and the stored summary body, `used_content` holds the claim body ref and `used_event_ids` the change event. A summary hidden at read time by 8.3 is no evidence of blocked sending or storing: assert the provider input and the stored original.
- Epic note: automatically added perspectives may be dropped, but user-selected answers and materials are never silently dropped. A selected answer that uses the claim's change event as source, or a selected material whose deletion was requested, is refused as today (no provider call, no charge, no new summary stored), without disclosing a hidden material id or the deletion fact; 8.28's guards for an existing summary's dependent text and for deletion during the call stay.

**Never:**
- No schema, wire, event or migration change; no change to the private question, the four other services, deletion services or 8.28's root fence; no change to what the summary refuses today. Do not start another ticket; do not refuse the whole summary because of one claim.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Control | claim cites original M, M revised, no request; selected answer unrelated | claim in prompt and stored summary; provenance holds claim body ref and M's revision event | none |
| Requested lineage | same, deletion of M requested before the summary | summary stored and readable; claim marker absent from prompt and stored text; no claim body ref nor M change event in provenance; withheld notice only | none |
| Requested dispute | dispute with one qualifying claim (either side) | dispute text not in prompt; relation event not in provenance; unrelated perspective still sent | none |
| Plain citation | request but no change after citation | independent claim stays | none |
| Selected rooted answer | selected answer whose provenance uses M's change event, M requested | refused, 0 provider calls, 0 charge, nothing stored | existing `Invalid`, no id or deletion fact |
| Selected requested material | selected material M, deletion requested, other valid input present | refused as today | existing, no leak |
| Asker cannot read M | M readable only by another member | classified by a real prompt (reproduce or refute) | none |

</intent-contract>

## Code Map

- `crates/application/src/services/ai_session.rs` -- `compose_summary_with_progress` (~l.1222): `ContextAssembler::perspectives(&snapshot, owner)`; the `fold = Fold::from_snapshot(&snapshot)` (~l.1149) already exists; `ask_question_with_progress` (~l.455) is the pattern.
- `crates/application/src/services/context_assembler.rs` -- `perspectives_unrequested(snapshot, viewer, &fold)`, `lineage_requested` (~l.304), `share_summary` (~l.881, withheld notice, `used_content`/`used_event_ids`).
- `crates/application/tests/deletion_dependents.rs` -- `PqWorld` (~l.4244; claim over M, claim over U, `PqChange`, `PqDispute`, `request_up_front`, `assert_rooted_claim_withheld`), `HiddenRoot` (~l.2587; session with a turn `copy`, `summary()`, `summarize(..)`, `CountingModel`), `AnyModel::prompt()`, `Session::turn`, `used(..)`, `World::session`. New tests named `summary_requested_lineage_*`.
- Do not change: private question, other services, wire, schema.

## Tasks & Acceptance

Stage rule: Stage 1 only (tests, no product change) until `## Implementation Notes` records the red run; the orchestrator runs every compiler and test.

**Execution:**
- [x] Stage 1: `crates/application/tests/deletion_dependents.rs` -- `summary_requested_lineage_*` tests: control, revised, withdrawn, dispute both sides, unrelated kept, plain citation, unreadable original, selected rooted answer refused, selected requested material refused -- failing-first evidence
- [x] Stage 2: `crates/application/src/services/ai_session.rs` -- `perspectives_unrequested` with the existing fold in `compose_summary_with_progress` only
- [x] `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 8.39 section; correct the 8.36 (c) and 8.38 (b) notes that say the summary is unchanged, and the epic/plan claims no longer true

**Acceptance Criteria:**
- Given a claim citing a revised original whose deletion was requested before the summary, when the summary is composed, then provider prompt and stored summary carry no mark of the claim, provenance has no claim body ref nor the change event; the control has all.
- Given a dispute with one qualifying claim, then its text is not sent, no relation event is in provenance, an unrelated perspective is still sent and the summary is stored and readable.
- Given a selected answer using the change event, or a selected requested material, then the call is refused with no provider call, charge or summary and no hidden id.
- `cargo test -p ideapot-application --test deletion_dependents summary_requested_lineage` fails before and passes after; `hidden_root` passes; `model_admission` conformance passes on memory, Turso, PG; `cargo xtask verify` exits 0.

## Implementation Notes

- Route full (tests alone exceed 100 lines). Children were blocking `omp -p` processes (read/edit/write/grep/glob; edit-only); the orchestrator ran `cargo fmt --all` and every compiler and test (`RUST_LOG=warn RUST_BACKTRACE=0`, inherited `CARGO_TARGET_DIR`, logs under `/tmp/b839`).
- The Stage 1 child wrote tests and the one-line product change in one session (it had no compiler); the orchestrator then recorded the red run by restoring the old call (stash of `ai_session.rs`, later a one-line edit), so failing-first holds: `cargo test -p ideapot-application --test deletion_dependents summary_requested_lineage` on the old code exit 101, 6 passed, 5 failed (`red-2.log`, and after the patch round `red-3.log`): revised, withdrawn, dispute with the rooted claim first, dispute with it second, and the unrelated-perspective test (it asserts the rooted claim is withheld) all fail with "the claim over the requested original is in the prompt" -- the provider input, not the 8.3 read-time mask. The first red run (`red-1.log`) failed on the read-time `withholds` check, which the ticket says is no evidence, so the helper was reordered to judge prompt and provenance first and the readable check last.
- Passing from the start (control or refuted): the control without a request (claim, dispute and change event in prompt, stored body and provenance), the plain citation without a change event, the asker who cannot read the original (refuted by input construction: the lineage events are collected only from originals the viewer can read, as in 8.38), the control selected answer, the selected rooted answer (refused as `Invalid("Evidence changed — regenerate before use")` before any context is read: it rests on a requested original; no provider call, no event, no charge) and the selected requested material (`Denied`). These are the existing refusals the epic note says to keep; the diff does not touch them.
- Stage 2: `compose_summary_with_progress` uses `ContextAssembler::perspectives_unrequested(&snapshot, owner, &fold)` with the `fold` it already builds. `ContextAssembler::perspectives` lost its last caller and was deleted; `perspectives_with_fold` stays.
- Patch round (see the Review Triage Log): `EchoingModel` makes the stored summary body reflect the claim marker (control: body holds it; requested: absent); the selected-answer refusal is pinned to the observed `Invalid` (the child's code reading said `Conflict`; the run said `Invalid`, the matrix was right); `assert_refused` compares the whole result.
- Race windows are not new tests: `context_stream_versions` pins every claim stream and every cited material's registration stream, so a request landing between assembly and send is the existing `Conflict`/`CallConflict` (8.28 `hidden_root` tests, passing).
- Files: `services/ai_session.rs`, `services/context_assembler.rs`, `tests/deletion_dependents.rs`, `deferred-work.md` (8.39 section, 8.36 (c) and 8.38 (b) corrected); no `docs/` file made a claim about the summary's lineage handling (grep).

## Plan Change Log

## Review Triage Log

### 2026-12-19 — Review pass
- verdicts: 24 findings — high 0, medium 0, low 12 (7 patched, 5 rejected), false 12, maybe-false 0 (rows: blind 10, edge 8, gap 2, intent 4)
- reviewer note: four lenses ran as blocking child `omp -p` processes (read-only; outputs `/tmp/b839/rev-*.out`) launched in one message over `/tmp/b839/diff.patch`.
- findings:
  - blind 1 `[false]` `[reject]` failing-first not met, no red run -- the lens saw the diff before the red run; `red-2.log` and `red-3.log` record it (5 of 11 fail on the old code).
  - blind 2 `[false]` `[reject]` plan metadata stale -- filled at finalization.
  - blind 3 `[low]` `[patch]` refusal class unpinned and the matrix said `Invalid` -- the run showed `Invalid("Evidence changed — regenerate before use")`; the test pins it exactly via `assert_eq!` on the whole result.
  - blind 4 `[low]` `[patch]` refusal check by `Debug` substring only -- `assert_refused` now compares the whole result to the expected error and keeps the id/deletion-word check on top.
  - blind 5 `[low]` `[reject]` tests coupled to prompt wording and `FRESH_ANSWER` -- the same coupling guards the 8.38 tests; a wording change fails the controls first.
  - blind 6 `[low]` `[reject]` unrelated-perspective test redundant -- it is the only test that checks both the withheld claim and a kept other claim body in provenance for one summary.
  - blind 7 `[low]` `[reject]` coverage gaps (in-call request, several qualifying records, server layer) -- in-call windows are the pinned streams of 8.28 (`hidden_root`, passing); the withheld notice is one marker per record whatever the count; the server targets that compose summaries are run (Verification).
  - blind 8 `[low]` `[reject]` unreadable-original test loops two cases -- the assertion messages carry `what`, so the failing case is named.
  - blind 9 `[low]` `[reject]` doc chain `정정(8.38)… 정정(8.39)` in 8.36 (c) -- one pointer sentence per ticket is the file's pattern; collapsing it would rewrite 8.36's record.
  - blind 10 `[false]` `[reject]` the 8.39 section reports no verification -- filled at finalization (commands, counts, exits).
  - edge 1 `[false]` `[reject]` plain-citation test may fail `assert_readable` -- the test passes (`green-3.log`): without a change event nothing is derived from the original.
  - edge 2 `[false]` `[reject]` unreadable-original test `assert_readable` may fail spuriously -- passes (`green-3.log`): the lineage events are never collected for the unreadable original.
  - edge 3 `[low]` `[patch]` refusal accepted as Conflict or Invalid -- same as blind 3.
  - edge 4 `[false]` `[reject]` a request landing after the first snapshot can reach the provider -- `context_stream_versions` pins every claim stream and each cited material's registration stream; a request appends to the material stream and the pre-send refresh compares versions (`Conflict`; 8.28 windows, `hidden_root` passes).
  - edge 5 `[low]` `[patch]` notes list the unrelated-perspective test as green from the start -- notes corrected (it is red on the old code).
  - edge 6 `[false]` `[reject]` failing-first unproven, the 8.39 doc claims the fix though never run -- see blind 1; the 8.39 section now records the runs.
  - edge 7 `[low]` `[patch]` documented refusal class differs from the code -- same as blind 3, pinned to the observed value; the doc section names it.
  - edge 8 `[false]` `[reject]` exclusion holds for the first snapshot only -- same as edge 4; a later request lands on a pinned stream.
  - gap 1 `[low]` `[patch]` `ContextAssembler::perspectives` is dead after the change -- confirmed by grep (only `perspectives_with_fold` called it); deleted.
  - gap 2 `[false]` `[reject]` no red/green run recorded -- see blind 1.
  - intent 1 `[false]` `[reject]` evidence not delivered in the diff -- runs are recorded in this plan, not in the diff.
  - intent 2 `[low]` `[patch]` the stored body is not asserted to carry or lack the claim marker (the fake model answers a fixed text) -- `EchoingModel` echoes the claim when the prompt carries it; the control asserts it is in the stored body, the requested case asserts it is absent.
  - intent 3 `[false]` `[reject]` store/conformance surface untouched -- the change adds no store code; the shared `model_admission` scenario is run per store and recorded separately from the service reproduction.
  - intent 4 `[false]` `[reject]` "unchanged" guards only asserted -- `hidden_root` (11) and the `model_input_root` tests that cover those guards pass unchanged.

## Auto Run Result

- **Status:** done, route full (blocking child `omp -p` implementers: Stage 1+2 and one patch round; read/edit/write/grep/glob only), review thorough (four blocking child `omp -p` lenses, read-only).
- **Summary:** the share summary assembled its perspectives with `ContextAssembler::perspectives`, so a claim (or a dispute with one such claim) whose cited original had its deletion requested before the summary and was later revised or withdrawn put its body and the original's change event into the provider prompt and the stored summary's `used_content`/`used_event_ids`. `compose_summary_with_progress` now uses `perspectives_unrequested` (8.36's `lineage_requested`) with the fold it already builds: the record is withheld before any body is read, only the existing withheld notice remains and unrelated perspectives are still sent. Selected answers and materials keep today's refusals; the now unused `ContextAssembler::perspectives` is deleted.
- **Files changed:** `crates/application/src/services/{ai_session,context_assembler}.rs`, `crates/application/tests/deletion_dependents.rs` (11 `summary_requested_lineage_*` tests), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (8.39 section; 8.36 (c) and 8.38 (b) corrected), this plan.
- **Review breakdown:** 24 findings, 0 high, 0 medium; 7 low rows patched in one patch round (refusal pin x3 rows, `Debug`-substring check, stale note, dead helper, stored-body echo); 0 deferred; 17 rejected with reasons in the log (12 `false`, 5 `low` not worth the added complexity). `followup_review_recommended: false` (no high, fewer than two medium patched).
- **Verification (`RUST_LOG=warn RUST_BACKTRACE=0`, inherited `CARGO_TARGET_DIR`, logs under `/tmp/b839`):**
  - Before the fix, `cargo test -p ideapot-application --test deletion_dependents summary_requested_lineage`: exit 101, 5 of 11 failed (`red-3.log`; first run `red-2.log` also 5 of 11; `red-1.log` failed on the read-time check and led to the helper reorder).
  - After: the same filter exit 0, 11 passed; `deletion_dependents` exit 0, 85 passed (`green-3.log`); `... hidden_root` exit 0, 11 passed (service level, memory store).
  - `cargo test -p ideapot-application --tests --no-fail-fast` exit 0, 93 targets ok (`app-tests.log`).
  - Per store `model_admission` (store guard, not the service reproduction): `persistence_conformance` exit 0 (1 passed), `turso_persistence_conformance --features turso` exit 0 (1 passed), `pg_persistence_conformance --features pg -- --include-ignored` exit 0 (1 passed; testcontainers, no compose stack).
  - Server: `ask_progress_access` (10), `ai_jobs_progress_access` (15), `ai_input_budget_config` (1), `individualized_questions_access` (1), `material_deletion_access` (1): exit 0.
  - `cargo fmt --all -- --check` exit 0; `cargo clippy -p ideapot-application -p ideapot-adapters --features pg,turso --tests -- -D warnings` exit 0; `cargo xtask verify` exit 0 ("ALL GUARDS PASSED", `xtask-verify.log`).
  - `RUST_LOG=warn cargo test --workspace --no-fail-fast` (run last, on the final tree, in the background) exit 0, 292 test targets `ok`, 5207 passed, 0 failed (`workspace.log`; the first half hour was compile).
- **Residual risks:** the new service tests run on the memory store only; the Turso/PG guard is covered by the shared `model_admission` scenario, which this change did not touch.

## Verification

**Commands (`RUST_LOG=warn RUST_BACKTRACE=0`; logs under run-owned `/tmp/b839`):**
- `cargo test -p ideapot-application --test deletion_dependents summary_requested_lineage` -- before and after; `... hidden_root`
- `model_admission` on `persistence_conformance`, `turso_persistence_conformance --features turso`, `pg_persistence_conformance --features pg -- --include-ignored`
- `cargo test -p ideapot-application --tests --no-fail-fast`; server summary/session targets; `cargo xtask verify`; final `cargo test --workspace --no-fail-fast`
- `tickets.py status epic-audit-and-deletion` -- `problems` empty
