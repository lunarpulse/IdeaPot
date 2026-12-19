---
title: '8.38 개인 질문에서 삭제 요청된 원자료에 의존하는 주장과 분쟁을 제외한다'
type: 'bugfix'
ticket: '38'
created: '2026-12-19'
status: 'done'
baseline_revision: '370be111b0db09bf350864e865585cad4fef316b'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-36-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-ai-28-plan.md'
warnings: []
deferred:
  - summary: >-
      The share summary (`compose_summary_with_progress`) still assembles its perspectives with `ContextAssembler::perspectives`, so a claim whose lineage event belongs to an original whose deletion was requested before the call can still put that event into the summary prompt and its stored provenance.
    evidence: |-
      `ai_session.rs` summary function keeps `ContextAssembler::perspectives(&snapshot, owner)`; the ticket scopes only the private question and 8.28 fences the race. Not reproduced for the summary: the same mechanism as the 8.38 red tests would settle it (a `PqWorld`-style fixture calling `compose_summary_with_progress`).
    location: >-
      crates/application/src/services/ai_session.rs:compose_summary_with_progress
    severity: low (unverified)
---

<intent-contract>

## Intent

**Problem:** The private question (`ask_question_with_progress`) builds its perspectives with `ContextAssembler::perspectives`, which keeps a claim (or dispute) record whose citation lineage rests on an original whose deletion was requested before the call: a later revision or withdrawal of that original puts the original's change event into the prompt and into the stored answer's `used_event_ids`. 8.36 closed this for breadth/depth and automatic questions (`perspectives_unrequested`, `lineage_requested`) and left the private question as deferred item (c).

**Approach:** Reproduce the case with a test that fails on the current code, then make the private question assemble its perspectives with the 8.36 exclusion so the record is withheld (existing withheld marker only) before any body is read.

## Boundaries & Constraints

**Always:**
- Failing-first: the first AC's test fails on the current code before the product change; a path that does not reproduce is recorded `refuted` with code evidence.
- Reuse 8.36's `lineage_requested` through `perspectives_unrequested`; a claim or dispute is excluded when the lineage of either claim of it qualifies, before its body is read; the withheld marker is the existing one; no dispute text reaches the provider and no relation event lands in the answer's provenance.
- An unrelated perspective of the same question is still sent and the answer is stored and readable; a plain citation alone (no later change event) hides no independent claim and refuses no question.
- Distinguish an asker who can read the original from one who cannot (8.28 `hidden_root` fixtures); the control without a request keeps the claim in the prompt and the revision event in the stored provenance.

**Never:**
- No schema, wire, event or migration change; no change to the share summary (`compose_summary_with_progress` keeps `perspectives`), to the four other services, to deletion services or to 8.28's root fence.
- Do not start another ticket; do not refuse the whole question because of one claim.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Control | claim cites original M, M revised, no request | claim in provider prompt; stored provenance holds M's revision event | none |
| Requested lineage | same, deletion of M requested before the question | answered; claim marker absent from prompt and stored answer; provenance has no M revision event or claim body ref; withheld marker only | none |
| Requested dispute | dispute whose one claim qualifies | dispute text absent from prompt; dispute event not in provenance | none |
| Unrelated perspective | other claim over another original | still in prompt; answer stored and readable | none |
| Asker cannot read M | M readable only by another member | case classified (reproduce or refuted) with input construction and a real prompt | none |

</intent-contract>

## Code Map

- `crates/application/src/services/ai_session.rs` -- `ask_question_with_progress` (~l.454): `ContextAssembler::perspectives(&workbench_snapshot, owner)`; the summary at ~l.1208 also uses `perspectives` and must stay.
- `crates/application/src/services/context_assembler.rs` -- `perspectives_unrequested(snapshot, viewer, &fold)`, `perspectives_inner(.., exclude_requested)`, `lineage_requested` (~l.304); takes a `Fold` (`super::workbench::Fold::from_snapshot(&snapshot)`).
- `crates/application/src/services/automatic_questions.rs` ~l.1759 and `breadth_depth.rs` ~l.435 -- the pattern to copy (fold built once, `perspectives_unrequested`).
- `crates/application/tests/deletion_dependents.rs` -- `World`, `HiddenRoot` (private question fixture: `question(..)`, `CountingModel`), `OtherWorld` (claim/dispute/revise fixtures `cite`, `revise`, `request_up_front`, `AnyModel::prompt()`), `assert_revised_cited_requested_up_front_answered_without_record` (assertions to mirror). New tests are named `private_question_requested_lineage_*`.
- Do not change: summary, the four services, wire, schema.

## Tasks & Acceptance

Stage rule: Stage 1 only (tests, no product change) until `## Implementation Notes` records the red run; the orchestrator runs every compiler and test.

**Execution:**
- [x] Stage 1: `crates/application/tests/deletion_dependents.rs` -- `private_question_requested_lineage_*` tests: control, claim, dispute, unrelated perspective kept, readable vs unreadable original, stored answer provenance -- failing-first evidence
- [x] Stage 2: `crates/application/src/services/ai_session.rs` -- build the fold and use `perspectives_unrequested` in `ask_question_with_progress` only -- the 8.36 exclusion
- [x] `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 8.38 section; correct the 8.36 (c) note and any docs claim that no longer matches

**Acceptance Criteria:**
- Given a claim citing a revised original whose deletion was requested before the question, when the private question runs, then the provider prompt and stored answer carry no mark of that claim, and the answer's provenance has no body reference of it nor the revision event; the control without a request has both.
- Given a dispute with one claim so rooted, then its text is not sent and no relation event is in provenance, while an unrelated perspective is still sent and the answer is stored and listed.
- Given an asker who cannot read the original, then the case is classified by a real prompt (failing test or refutation).
- `cargo test -p ideapot-application --test deletion_dependents private_question_requested_lineage` fails before and passes after; `hidden_root` tests pass; `model_admission` conformance passes on memory, Turso, PG; `cargo xtask verify` exits 0.

## Implementation Notes

- Route full (tests alone exceed 100 lines). Children were blocking `omp -p` processes (read/edit/write/grep/glob; edit-only); the orchestrator ran `cargo fmt --all` and every compiler and test (`RUST_LOG=warn RUST_BACKTRACE=0`, inherited `CARGO_TARGET_DIR`, logs under `/tmp/b838`).
- Stage 1 (child): eight `private_question_requested_lineage_*` tests (fixture `PqWorld`). Red run on unchanged product code (`/tmp/b838/red-1.log`): `cargo test -p ideapot-application --test deletion_dependents private_question_requested_lineage` exit 101, 4 passed, 4 failed -- revised cited original, withdrawn cited original, dispute with the rooted claim first, dispute with it second: "the claim over the requested original is in the prompt". Passing from the start: the control without a request (claim, dispute and revision event are in prompt and provenance), the plain citation without a change event (nothing hidden, nothing refused), the unrelated perspective kept, and the asker who cannot read the original -- refuted by input construction (`visible_evidence_changes` collects change events only for originals the asker can read, so the claim has no lineage event of M with or without a request; real prompt and stored provenance asserted).
- Stage 2 (child): `ask_question_with_progress` builds one `Fold` and uses `ContextAssembler::perspectives_unrequested` (8.36's `lineage_requested`), the summary keeps `perspectives`. Green: the eight tests pass (`green-1.log`), `deletion_dependents` 71 passed, `hidden_root` 11 passed.
- Review patch round (see the Review Triage Log): a selected objection (`objection_id`) goes through `selected_objection`, not `perspectives_inner`, and carried the rooted claim's body and change event. Child 1 added three tests (refusal, control without request, plain-citation control); red run `/tmp/b838/red-2.log`: 11 tests, 1 failed (the refusal test, `Ok` instead of `Invalid`). Child 2 added `ContextAssembler::objection_rests_on_requested_lineage` and the refusal `Invalid(SOURCE_NOT_SENT)` after `objection_rests_on_unsent_source` (the connector precedent; nothing is sent, no deletion fact). Green: 11 passed, `deletion_dependents` 74 passed.
- Files: `services/ai_session.rs`, `services/context_assembler.rs`, `tests/deletion_dependents.rs`, `deferred-work.md` (8.38 section, 8.36 (c) corrected); no docs file other than `deferred-work.md` made a claim about the private question's lineage handling (grep of `docs/` and README-class files).

## Plan Change Log

## Review Triage Log

### 2026-12-19 — Review pass
- verdicts: 20 findings — high 0, medium 5, low 9, false 6, maybe-false 0 (rows: blind 7, edge 3, gap 3, intent 7; the five medium rows are one root cause, the selected objection)
- reviewer note: four lenses ran as blocking child `omp -p` processes (read-only; outputs `/tmp/b838/rev-*.out`) launched in one message over `/tmp/b838/diff.patch`.
- findings:
  - blind 1 `[false]` `[reject]` plan file unfinished -- the plan record is filled at finalization by the orchestrator, as in every plan of the series.
  - blind 2 `[low]` `[defer]` the share summary has the same leak -- pre-existing, the intent names only the private question; recorded in the plan `deferred` and `deferred-work.md` 8.38 (b).
  - blind 3 `[medium]` `[patch]` no test of the objection branch -- real (see edge 1); three tests added, red then green.
  - blind 4 `[low]` `[reject]` thin matrix (no revised-before-request order, no multi-claim, no cancelled request, registrant asking) -- order and multi-claim semantics are `lineage_requested`, tested by 8.36 on three services; a request cannot be cancelled (8.36 triage); a fix would only add fixtures.
  - blind 5 `[low]` `[reject]` unrelated-perspective test weak -- it asserts the standalone record and the body in `used_content`; an event-id assertion adds no discrimination.
  - blind 6 `[low]` `[reject]` copied prompt strings -- the control tests assert the same strings are present, so a wording change fails the control instead of passing the absent assertions vacuously.
  - blind 7 `[false]` `[reject]` verification record not durable -- the plan holds the commands, counts and exits; log paths are run-owned like every plan of the series; no docs claim other than `deferred-work.md` exists.
  - edge 1 `[medium]` `[patch]` `selected_objection` adds the rooted claim and its change events without `lineage_requested` -- confirmed by red test `..._objection_on_a_rooted_claim_is_refused_before_any_provider_call`; fixed with a refusal before any provider call (`Invalid(SOURCE_NOT_SENT)`, the connector-objection precedent).
  - edge 2 `[medium]` `[patch]` no test selects an objection -- same root cause as edge 1; tests added.
  - edge 3 `[medium]` `[patch]` the "excluded before any body is read" claim fails for an objection -- same root cause as edge 1.
  - gap 1 `[medium]` `[patch]` same as edge 1/2 (reproduction demonstrated by the lens, then by the red run).
  - gap other 1 `[low]` `[patch]` `deferred-work.md` omits the objection path and the summary -- 8.38 section now records both.
  - gap other 2 `[false]` `[reject]` the red/green counts are unsupported by the plan -- Implementation Notes record them.
  - intent 1 `[false]` `[reject]` single call site / other private-question entry points -- `rg 'ContextAssembler::perspectives\b'` finds only the two sites in `ai_session.rs` (question, now `perspectives_unrequested`; summary, out of scope); server and web call the service function.
  - intent 2 `[low]` `[reject]` the stored answer body check is vacuous with a fixed model answer -- a model can only echo what the prompt carries; the prompt and provenance (`used_event_ids`, `used_content`, roots) are asserted, which is what discriminates.
  - intent 3 `[low]` `[reject]` the unreadable-original case is a refutation, not a reproduction -- the intent allows refutation by input construction with a real prompt; done.
  - intent 4 `[false]` `[reject]` race and conformance checks are not in the diff -- they are runs, recorded under Verification (`hidden_root`, `model_admission` on memory, Turso, PG).
  - intent 5 `[low]` `[defer]` the summary keeps `perspectives` -- same as blind 2.
  - intent 6 `[false]` `[reject]` plan file state (in-progress, empty log) -- the lens saw the plan before finalization.
  - intent 7 `[low]` `[reject]` per-store counts not separated -- the 8.38 section and Auto Run Result list the service-level and per-store runs separately.

## Verification

**Commands (A8; `RUST_LOG=warn RUST_BACKTRACE=0`; logs under run-owned `/tmp/b838`):**
- `cargo test -p ideapot-application --test deletion_dependents private_question_requested_lineage` -- before and after; `... hidden_root`
- `cargo test -p ideapot-application --test persistence_conformance model_admission`; `cargo test -p ideapot-adapters --features turso --test turso_persistence_conformance model_admission`; `cargo test -p ideapot-adapters --features pg --test pg_persistence_conformance model_admission -- --include-ignored`
- `cargo test -p ideapot-application --tests`; AI-session server/web test targets; `cargo xtask verify`
- `uv run _bmad/method/scripts/tickets.py --project-root . status epic-audit-and-deletion` -- `problems` empty

## Auto Run Result

- **Status:** done, route full (blocking child `omp -p` implementers: Stage 1 tests, Stage 2 product change, two patch rounds; read/edit/write/grep/glob only), review thorough (four blocking child `omp -p` lenses, read-only).
- **Summary:** the private question assembled its perspectives with `ContextAssembler::perspectives`, so a claim (or a dispute with one such claim) whose citation lineage rests on an original whose deletion was requested before the call, and which was later revised or withdrawn, put its body and the original's change event into the provider prompt and the stored `used_event_ids`. `ask_question_with_progress` now builds its `Fold` once and uses `perspectives_unrequested` (8.36's `lineage_requested`): the record is withheld before any body is read, only the existing withheld notice remains, and unrelated perspectives are still sent. Review found that a selected objection (`objection_id`) bypassed the exclusion through `selected_objection`; it is refused before any provider call with `Invalid(SOURCE_NOT_SENT)` (the connector-objection precedent) via `objection_rests_on_requested_lineage`. An asker who cannot read the original is refuted by input construction (no lineage event for unreadable originals, with or without a request); a plain citation hides nothing and refuses nothing.
- **Files changed:** `crates/application/src/services/{ai_session,context_assembler}.rs`, `crates/application/tests/deletion_dependents.rs` (11 `private_question_requested_lineage_*` tests), `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` (8.38 section, 8.36 (c) corrected), this plan.
- **Review breakdown:** 20 findings: 5 patched rows (one root cause, the selected objection: tests plus fix; plus one doc row), 2 deferred (the share summary, one `deferred` item), 13 rejected with reasons in the log (6 `false`). `followup_review_recommended: false`: one distinct medium root cause was patched, no high.
- **Verification (`RUST_LOG=warn RUST_BACKTRACE=0`, inherited `CARGO_TARGET_DIR`, logs under `/tmp/b838`):**
  - Before the fix, `cargo test -p ideapot-application --test deletion_dependents private_question_requested_lineage`: exit 101, 4 of 8 failed (`red-1.log`); after the objection tests were added: exit 101, 1 of 11 failed (`red-2.log`).
  - After: the same filter exit 0, 11 passed; `deletion_dependents` exit 0, 74 passed; `... hidden_root` exit 0, 11 passed (service level, memory store).
  - `cargo test -p ideapot-application --tests --no-fail-fast` exit 0 (93 targets ok, `app-tests-2.log`).
  - Per store `model_admission`: `persistence_conformance` exit 0 (1 passed), `turso_persistence_conformance --features turso` exit 0 (1 passed), `pg_persistence_conformance --features pg -- --include-ignored` exit 0 (1 passed; the existing `postgres:18.6` image through testcontainers, no compose stack, no image build).
  - Server AI-session targets: `ideapot-server --test ask_progress_access` (10), `ai_jobs_progress_access` (15), `ai_input_budget_config` (1), `individualized_questions_access` (1): exit 0.
  - `cargo fmt --all -- --check` exit 0; `cargo clippy -p ideapot-application -p ideapot-adapters --features pg,turso --tests -- -D warnings` exit 0; `cargo xtask verify` exit 0 (`xtask-verify.log`, "ALL GUARDS PASSED").
  - `cargo test --workspace --no-fail-fast` exit 0, 292 test targets `ok`, 5196 passed, 0 failed (`workspace.log`, 30 minutes of it compile).
- **Residual risks:** the share summary keeps `perspectives` (deferred, low, unverified); a selected objection on a rooted claim is refused rather than answered without it (a deliberate choice, recorded in `deferred-work.md` 8.38); the new service tests run on the memory store only, the Turso/PG guard is covered by the shared `model_admission` scenario, which this change did not touch.
