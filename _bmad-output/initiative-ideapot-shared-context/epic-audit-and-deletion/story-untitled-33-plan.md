---
title: '8.33 삭제된 근거의 본문과 인용을 최종 응답에서 가린다'
type: 'bugfix'
ticket: '33'
created: '2026-12-18'
status: 'done'
baseline_revision: 'a9ca7c1ecee1992efc6eccc5fb6220fd84f1e076'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-32-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** Four places let the text or the identity of a deletion-blocked source out of a final response. (A2) `session_payload` (`crates/web/src/routes.rs`) re-reads the snapshot after `session_sharing_content` assembled a summary; when a deletion lands in between, the outer pass only swaps the stale reasons, so the summary text and its input titles are serialized. (A4) A revision carrier with a material and version but no `cause` skips the cause check in the agreement and understanding reads, so a reader gets the blocked material's title and revision reason, and after erasure the missing title fails the whole read. (A7) The ordinary member's workbench drops the blocked material's row but still serializes its ID and version in claim evidence and in existing objection citations. (A8) `e2e/deletion-dependents.spec.ts` asserts Q&A 1's paragraphs inside summary 1 and never gives the turn a recorded material dependency, so leaving all private Q&A text and controls intact would pass.

**Approach:** One shared final presentation helper for both session passes that applies the withheld shape and clears inputs whenever the final impact withholds the summary; the cause-less historical carriers are checked against the material's deletion state before any material field is resolved; the final workbench projection strips blocked references for readers who may not ask about the deletion, with no deletion-specific count; the browser spec seeds a turn whose provenance records the material and asserts a distinct nonempty marker inside each output's own card and controls.

## Boundaries & Constraints

**Always:**
- Failing-first per finding (A2, A4, A7, A8): a test that fails on the current code before its fix. A finding that does not reproduce is recorded `refuted` with the observed response or card assertion, and that change is not made. A8 is confirmed by a control: with only turn withholding disabled (summary withholding kept) the browser assertion must fail.
- A2: after the final impact withholds a summary, no reader's serialized session (registrant or ordinary session owner) contains the summary's answer text or the titles of its inputs; the stale reasons stay each reader's existing policy (`shown_stale`). A summary not withheld is unchanged.
- A4: the check is the material's deletion state (`deletion_requested`), independent of a typed cause, for every reader (registrant included): no title, ID or reason in the agreement/understanding response right after the request and after the stored texts are erased; the read succeeds both times. A cause-less carrier of a non-blocked material still shows its details (existing test `causeless_legacy_reactions_keep_the_original_material_details_without_new_reasons`).
- A7: a reader who may not ask about the deletion (not the registrant, not a persisted administrator) gets no blocked material ID or version in `claims[].evidence`, `private_material_revisions` or `objections[].cited_evidence`, and no count of them (`inaccessible_evidence_count`, `evidence_unavailable_count`, `inaccessible_evidence_count` of the view and of objections stay as they would be without the citation). The claim and objection themselves and citations of other materials stay. The registrant/administrator read is unchanged.
- A8: Q&A and summary each carry a distinct nonempty marker; each marker is absent from its own card after the request, and the card's reuse controls (include, share) are blocked; the unrelated Q&A/summary cards are unchanged and usable.

**Never:**
- No change to behavior of unrelated reads, ports, wire types, migrations or the CLI; no new deletion-specific count or field on the wire.
- Do not start 8.34.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| A2 withheld at outer pass | summary readable at first pass, final impact withholds | answer is the withheld shape, `inputs` empty, per-reader stale reasons | n/a |
| A2 not withheld | final impact does not withhold | text and inputs kept, stale set | n/a |
| A4 cause-less, blocked | revision carrier, no cause, material deletion requested (stored text present or erased) | agreement change / understanding invalidation absent, reasons not naming it; read succeeds | n/a |
| A4 cause-less, other | same, other material | details shown as before | n/a |
| A7 ordinary reader | claim + objection cite blocked and unrelated materials | blocked citations absent, counts unchanged by them; claim, objection, unrelated citation remain | n/a |
| A7 registrant | same | evidence and pending row as before | n/a |

</intent-contract>

## Code Map

- `crates/web/src/sharing.rs` -- `session_sharing_content` final pass (the `for (summary, wire) in view.summaries.iter().zip(&mut summaries)` loop, withholds + inputs clear) and the new shared helper; unit tests live here (`final_projection_*`).
- `crates/web/src/routes.rs` -- `session_payload` outer summary loop (`shown_stale` only, no withholding): use the shared helper. Turns already use `impact.present` (`ai_impact.rs`).
- `crates/application/src/services/agreement.rs` (~l.319-353, legacy `changes` loop) and `understanding.rs` (~l.259-293, `invalidation`): add the `super::sharing::deletion_requested(&snapshot, material_id)` check before the title/reason are resolved; `context_reason::material_source` already does it for typed causes.
- `crates/application/src/services/workbench.rs` -- final projection after `still_allowed` (~l.1915-1990): strip blocked citations for readers where `!refs.deletion_requestable_by(principal, &administrators)`; `objection_models`, `private_material_revision`, `MaterialRefs::text_blocked`.
- `crates/application/tests/material_deletion.rs` -- `World`, `delete`, `racing`; new `final_projection_*` tests (A4 via `TopicAgreementService`/`TopicUnderstandingService` over a snapshot with `cause` cleared as in `understanding.rs::causeless_legacy_reactions_...`; erase via `RemovalTargets::trace` + `erase_requested`; A7 via `TopicWorkbenchService::read`).
- `e2e/deletion-dependents.spec.ts` (first test) -- ordering: unrelated Q&A first, then a claim citing the material and a revision of it (`workbench` helper in `e2e/support.ts`), then the dependent Q&A (its context carries the claim whose `state_events` name the material stream's revision event: that is the recorded provenance); per-card markers.
- Do not change: `ai_impact.rs` semantics, `ModelAnswer`/wire shapes, `claim_record.rs`.

## Tasks & Acceptance

Stage rule: Stage 1 (tests, plus the behavior-preserving extraction of the helper for A2) until `## Implementation Notes` records the red runs; Stage 2 (production) follows. The orchestrator runs every compiler and test.

**Execution:**
- [ ] Stage 1: web `present_summary` extraction (current outer-pass behavior) + `final_projection_*` unit tests; `material_deletion.rs` `final_projection_*` tests for A4 and A7; e2e spec rewrite (A8).
- [ ] Stage 2: helper withholds; both passes use it; A4 checks; A7 strip.
- [ ] Docs: `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` new 8.33 section; any doc claim that no longer matches.

**Acceptance Criteria:**
- Given a summary withheld only by the final impact, when the session is serialized for the registrant and for an ordinary owner, then neither the summary marker nor an input title appears.
- Given cause-less revision history of a blocked material in agreement and understanding, when read right after the request and after erasure, then both reads succeed and carry no title, ID or reason of it.
- Given a claim and an objection citing a blocked and an unrelated material, when an ordinary member reads the workbench, then only the unrelated citation is present and no count mentions the blocked one.
- Given the browser spec, when turn withholding alone is disabled, then it fails on the Q&A card assertions.

## Implementation Notes

Stage 1 (tests, plus the behavior-preserving extraction `present_summary` for A2) and Stage 2 (production) were written by blocking child `omp -p` processes (read/edit/write/grep/glob, no skills/rules/context files; prompts `/tmp/b833/p-*.txt`, outputs `/tmp/b833/*.out`). The orchestrator ran `cargo fmt --all` and every compile/test. Red runs on the unchanged production code (`RUST_LOG=warn RUST_BACKTRACE=0`, `CARGO_TARGET_DIR` inherited):
- A4/A7: `cargo test --no-fail-fast -p ideapot-application --test material_deletion final_projection` exit 101, 0 passed / 3 failed (log `/tmp/b833/red-app.log`): the agreement and the understanding read leak the blocked material's title to the registrant right after the request; the ordinary member's workbench serializes the blocked material's id. All three confirmed.
- A2: `cargo test --no-fail-fast -p ideapot-web --features server final_projection` exit 101, 2 passed (controls) / 1 failed (`red-web.log`): the registrant's summary still serializes the answer marker and the input title after `present_summary(.., withheld = true)`. Confirmed (the helper body is the pre-change outer pass of `session_payload`, extracted without behavior change).
- A8: a browser-spec defect, confirmed by the control run: with the turn dependency tracing of `ai_impact.rs` disabled (`session.turns` excluded from the nodes) and summary withholding kept, the rewritten spec fails on the dependent Q&A card (`Expected substring: "Made from an original whose deletion was requested"`, evidence `/tmp/b833/evidence6/pg.log`, 1 failed / 3 passed). Two earlier control attempts did not fail and were fixed: (1) the first spec version searched the asker's own question as written text (spec defect, fixed); (2) the unrelated summary was composed after the claim and so was itself withheld, because a summary's context carries every claim record (moved before the claim); (3) disabling only the payload's turn withholding in `routes.rs` does not fail the spec - the page hides a body whose reasons name the deletion, and a deeper layer also withholds - so that mutation was discarded and a payload-level assertion that could not fail was removed.
Production: `present_summary(wire, SummaryReading { inputs_visible, withheld, stale })` in `sharing.rs` is used by `session_payload` and the final pass of `session_sharing_content`; `agreement.rs`/`understanding.rs` check `deletion_requested` before resolving any material field; `workbench.rs` computes `blocked_from_reader` (text blocked and not requestable by the reader) and strips such citations from claim `evidence` and objection `cited_evidence` without raising any count. A first version also filtered `private_material_revisions` by that set; review showed it unreachable (`private_material_revision` only yields the reader's own Only-me material, whose registrant is always requestable) and it was removed.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 29 findings — high 0, medium 0, low 18, false 11, maybe-false 0 (blind 10 + edge 10 + verification-gap 1 + intent 8; the intent lens reports no severity, its rows are graded here)
- reviewer note: four lenses ran as blocking child `omp -p` processes (read/grep/glob only, no skills, rules, context files or session), launched in one message with the step file's prompts; diff `/tmp/b833/diff.patch` (48 kB, plan excluded), outputs `/tmp/b833/rev-*.out`.
- findings:
  - `[low]` `[reject]` blind 1 (agreement/understanding hide the material from the registrant, the workbench keeps it for the registrant/administrators): intended and stated in the ticket (item 3 "everyone" for the cause-less history, "ordinary reader" for claims); `material_source` already names a requested material to nobody.
  - `[low]` `[reject]` blind 2 (no typed-cause variant of the A4 tests): a typed cause is already refused by `context_reason::material_source`; the variant would pass before the change.
  - `[low]` `[reject]` blind 3 (workbench test covers one ordinary member and the registrant): the administrator branch is `deletion_requestable_by`, unchanged and exercised by the existing administrator tests; a non-member gets no read.
  - `[false]` `[reject]` blind 4 (other claim fields may carry the id): the final claim wire holds `evidence`, `interprets` (client statements), `private_material_revisions` and counts; the test asserts the id appears nowhere in the member's serialized view.
  - `[low]` `[patch]` blind 5 (two adjacent bools in `present_summary`, no wiring test): replaced the trailing parameters with the named struct `SummaryReading`, so a transposed argument cannot compile silently; unit tests updated.
  - `[false]` `[reject]` blind 6 (the sharing pass now clears `stale` for hidden inputs): `wire.stale` is always empty at that point in `session_sharing_content`, so nothing changes.
  - `[low]` `[reject]` blind 7 (`shown_stale` allocated although discarded): one small Vec per summary, no consumer-visible effect.
  - `[low]` `[reject]` blind 8 (understanding.rs reflow hides the guard): `rustfmt` output of a four-line guard; no behavior risk.
  - `[false]` `[reject]` blind 9 (e2e payload shapes may not match the wire): the CLI calls ran in all e2e runs (PG and Turso).
  - `[low]` `[reject]` blind 10 (e2e maintainability: `keptMarker` indexing, renumbering, comment naming a file, bare `unwrap`): cosmetic.
  - `[low]` `[reject]` edge 1 (all cause-less changes skipped leaves `context_change` empty): identical to the existing invalid-cause `continue` and to the hidden-material test (`changes` empty, `other_topic_changes` false); nothing names the material.
  - `[false]` `[reject]` edge 2 (the carrier's reason stays in `reasons`): `causes_since` builds causes only from `event.cause`, so a cause-less carrier never produces a reason.
  - `[low]` `[reject]` edge 3 (generic stale marker when the invalidation is dropped): hidden materials already yield `None` there.
  - `[low]` `[reject]` edge 4 (`deletion_requested` ignores stream/topic ids the Fold checks): `material_source` already uses the same helper; a mismatched request event needs a forged event.
  - `[low]` `[reject]` edge 5 (events x carriers scan): the neighboring code scans the snapshot per item as well; no measured cost.
  - `[false]` `[reject]` edge 6 (blocked citation indistinguishable from none): it should be; a not-allowed citation and a blocked one are different inputs and keep their own counts as before.
  - `[false]` `[reject]` edge 7 (other claim fields): same as blind 4.
  - `[false]` `[reject]` edge 8 (withheld but `!wire.available` keeps titles): an unavailable summary was never filled (answer `None`, inputs empty) in the first pass.
  - `[false]` `[reject]` edge 9 (stale clearing differs between passes): see blind 6.
  - `[false]` `[reject]` edge 10 (plan says no reasons name it): none can, see edge 2; the empty `context_change` matches the hidden-material behavior.
  - `[low]` `[patch]` gap 1 (the `private_material_revisions` filter is never exercised; removing it keeps every test green — verified true): the filter is unreachable (`private_material_revision` yields only the reader's own Only-me material and its registrant is requestable, so never in `blocked_from_reader`); removed the dead condition instead of adding a vacuous test.
  - `[low]` `[reject]` intent a (A2 tests call `present_summary`, not `session_payload`): the race needs the whole app state; both passes share the one function, and the ticket names the web unit tests as the check. Recorded in deferred-work (a).
  - `[low]` `[reject]` intent b (A4 tests cover OWNER and MEMBER only): the check is reader-independent by design; both readers are covered.
  - `[low]` `[reject]` intent c (claims and objections tested only right after the request): the stripped fields are ids and versions taken from events, which erasure of stored texts does not touch, so the projection does not depend on it.
  - `[low]` `[reject]` intent d (no Rust-level test of the personal answer card): the turn withholding is covered by `deletion_dependents`; the card is the browser spec's job (item 4 of the ticket) and its control is recorded.
  - `[false]` `[reject]` intent e (no record of failing-first, control or PG/Turso runs): `## Implementation Notes` and `## Auto Run Result` record each run.
  - `[low]` `[reject]` intent f (the helper merges two paths): that is the fix ("prefer one shared presentation helper").
  - `[false]` `[reject]` intent g (`blocked_from_reader` depends on `deletion_requestable_by`): descriptive; it is the registrant/administrator definition the ticket and `pending_deletions` already use.
  - `[low]` `[reject]` intent h (registrant control only in the workbench test): agreement/understanding intentionally treat all readers alike.

## Design Notes

A summary withheld at the final impact must lose its text in the same function that decides the final reasons, otherwise the two passes can disagree under a deletion that lands between them. A cause-less carrier is not "unverifiable and therefore harmless": the material's deletion state is the one fact that decides whether anything about it is named.

## Auto Run Result

**Status:** done. **Follow-up review recommended:** false (no high, no medium patched). Patched entries by verdict: low 2.

**Summary.** Both session passes now share one final presentation (`sharing::present_summary`) that withholds a summary the final impact withholds, so a deletion landing between them cannot send the answer text or the input titles. Agreement and understanding no longer name a deletion-requested material through a cause-less revision history, right after the request and after erasure. The ordinary member's workbench drops the blocked material's citations from claims and objections with no count. The browser spec seeds a turn with recorded material provenance and asserts a distinct marker and the reuse controls inside each output's own card.

**Findings.** A2 confirmed+fixed (web unit red: marker and input title serialized). A4 confirmed+fixed for agreement and understanding (red: title leaked to the registrant right after the request; the post-erasure whole-read failure follows from the same missing check and was not isolated by a separate red assertion since the first assertion fails earlier). A7 confirmed+fixed (red: blocked material id serialized to the ordinary member). A8 confirmed as a spec defect and fixed; the control (turn dependency tracing disabled, summary withholding kept) fails the spec on the dependent Q&A card.

**Files changed.**
- `crates/web/src/sharing.rs`, `crates/web/src/routes.rs` -- `present_summary`/`SummaryReading`, both passes; three `final_projection_*` unit tests.
- `crates/application/src/services/agreement.rs`, `understanding.rs` -- deletion check before any material field is resolved.
- `crates/application/src/services/workbench.rs` -- `blocked_from_reader` strip of claim evidence and objection citations.
- `crates/application/tests/material_deletion.rs` -- three `final_projection_*` tests and their fixtures.
- `e2e/deletion-dependents.spec.ts` -- first test rewritten (changed spec: `deletion-dependents.spec.ts`).
- `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` -- 8.33 section.

**Review.** Four lenses, 29 findings: patched 2 entries (blind 5 low: named struct; gap 1 low: dead private-revision filter removed), none deferred, 11 false and 16 low rejected with reasons in the log.

**Verification** (orchestrator, `RUST_LOG=warn RUST_BACKTRACE=0`, `CARGO_TARGET_DIR` inherited; logs in `/tmp/b833`):
- red (unchanged production code): `cargo test --no-fail-fast -p ideapot-application --test material_deletion final_projection` exit 101 (3 failed); `cargo test --no-fail-fast -p ideapot-web --features server final_projection` exit 101 (1 failed, 2 control tests passed).
- green after the fix and patches: the same two commands exit 0 (3 passed; 3 passed); `cargo test -p ideapot-application --test material_deletion` exit 0 (12 passed); `--test deletion_dependents --test understanding --test agreement --test objection --test deletion_progress` exit 0 (20 / 39 / 9 / 11 / 21 passed); `cargo fmt --all --check` exit 0.
- compose e2e on one run-owned stack at a time (`COMPOSE_ENV_FILES=/tmp/b833/e2e.env` generated from `.env.example` with random secrets, incl. `TRACER_SCOPE_ADMIN_PASSWORD`; `.env` untouched; each stack torn down by the script): `scripts/verify-browser.sh . <evidence> both --project=existing deletion-dependents.spec.ts material-deletion.spec.ts`: PG 13 passed (exit 0, 77 s on cached build; earlier full-build run 556 s); Turso first run 9 passed / 4 failed in `material-deletion.spec.ts` ("Removal confirmed, steps remain" wait; all four `deletion-dependents` passed), unchanged-code Turso baseline run of `material-deletion.spec.ts` alone also failed 2 of 9 (different tests, same wait), Turso rerun on the final tree 13 passed (exit 0). Two earlier PG runs failed on spec defects in the rewrite (see Implementation Notes) and were fixed.
- A8 control: PG run with `session.turns` excluded from the impact nodes (temporary, reverted): `deletion-dependents.spec.ts` 1 failed / 3 passed, exit 1, on the dependent Q&A card's withheld reason. Two other temporary mutations (payload-only turn withholding) did not fail the spec and were discarded.
- `cargo clippy --workspace --all-targets -- -D warnings` exit 0 (54 s, `/tmp/b833/clippy.log`); `cargo xtask verify` exit 0 (134 s, `/tmp/b833/xtask.log`, run on the final tree with this plan `done`; the `panicked` line in its log is the intended constitution self-check). `tickets.py status epic-audit-and-deletion`: `problems` null, ticket 33 `done`.
- The `check:helpers` and `typecheck` steps ran inside every compose run (`verify-browser.sh` runs `npm run check:helpers` and `npm run typecheck` before Playwright).

**Residual risk.** The A2 race at `session_payload` level is guarded by the shared helper and unit tests, not by a test that makes a deletion land between the two snapshots. `TopicWorkbenchService::objections` (no production caller) still returns a blocked material's citation. Turso `material-deletion.spec.ts` has a pre-existing timing flake. A registrant's own request tells the registrant nothing new; administrators keep their existing view.

## Verification

**Commands:**
- `cargo test -p ideapot-web --features server final_projection` -- expected: pass
- `cargo test -p ideapot-application --test material_deletion final_projection` -- expected: pass
- compose e2e (PG, one run-owned stack, torn down): `scripts/verify-browser.sh ... pg --project=existing deletion-dependents.spec.ts material-deletion.spec.ts` -- expected: pass
- `cargo xtask verify` -- expected: exit 0
