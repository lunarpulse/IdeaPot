---
title: '8.13 Limit who is told a deletion was requested on withheld AI answers and summaries'
type: 'bugfix'
ticket: '13'
created: '2026-12-17'
status: 'done'
baseline_revision: 'dc4356b4de7fd44136dd497b6265bd05a9a338ea'
route: 'full'
route_source: 'auto'
risk: 'high'
review: 'thorough'
review_source: 'pinned'
lenses_ran: ['blind-hunter','edge-case-hunter','verification-gap','intent-alignment']
review_loop_iteration: 0
followup_review_recommended: false
context:
  - '{project-root}/CONVENTIONS.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/epic-audit-and-deletion.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-plan.md'
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-9-plan.md'
warnings: ['oversized']
deferred: []
---

<intent-contract>

## Intent

**Problem:** 8.3 withholds the text of an AI answer or summary made from an original whose deletion was requested, and tells every reader the reason `SourceDeletionRequested` ("Made from an original whose deletion was requested"), whatever the reader may see. A recipient of a received share, or a member holding an Only-me copy, therefore learns that a deletion was requested, which 8.1 and 8.9 allow only to the people who may ask about it (the epic-end seam review of the e2e plan found this).

**Approach:** The text stays withheld for every reader. The reason is told only to a reader who may ask about the deletion of at least one original the output traces to: the topic member who can see that original and is its registrant or a persisted workspace administrator (the 8.9 `material_read` = `Pending` rule, decided from the server-stored policy, never a client role). Every other reader gets the form already used for an output whose source is gone: no text and the single reason `SourceWithdrawn`, in the same wire fields, the same UI sentences and the same replays.

## Boundaries & Constraints

**Always:** Behaviour that decides what the AI may be given again (`stale`, `withholds`, `is_stale`, selection, sharing refusals, revoked drafts and questions) keeps using the full internal judgment, whoever reads. Only what is presented to a reader (`AiAnswerWire.stale`, `AiSummaryWire.stale`, `SharingContentWire.stale`, view `stale` lists, replayed answers) goes through the reader-aware judgment. Fail closed: with no administrator list loaded, only the registrant is told. The administrator list is read from the store at presentation time (`WorkbenchReadPort::sharing_policy_administrators`), as 8.9 reads it.

**Never:** No new wire variant, copy label, count, id or store message; no change to who may request or ask about a deletion; no change to withholding itself; no change to the stored ledger or recovery record; no client-side role check.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Registrant reads own output | Output traces to a requested original they registered | Text withheld, reason `SourceDeletionRequested` and its note | none |
| Administrator who can see the original | Persisted administrator, output of any member | Same as registrant | none |
| Other member / share recipient / Only-me holder | Member who is neither | Text withheld, reasons `[SourceWithdrawn]` only, in private reads, shared content, summaries, replays | none |
| Output traces to two originals, one told | Reader may ask about one | Reason told (the reader already sees that row) | none |
| Administrator who cannot see the original (Only-me) | Visibility fails | Neutral form | none |
| Removed member / non-member | Topic access denied | Existing refusals, unchanged | existing |

</intent-contract>

## Code Map

- `crates/application/src/services/ai_impact.rs` -- `AiImpact`: add reader-aware `shown_stale`, `with_sharing_administrators`, `evaluate_for_reader`; `present` uses it. `stale`/`withholds` unchanged.
- `crates/application/src/ports/workbench.rs` -- `WorkbenchReadPort::sharing_policy_administrators` (default: none); overridden in `pg/topic_store.rs`, `turso/topic_store.rs`, `testkit/commit_memory.rs`.
- `crates/application/src/services/sharing.rs` -- `RenderedContent::reflect_stale`, `content()`: stale and the withheld answer shown through the reader-aware judgment.
- `crates/application/src/services/ai_session.rs` -- replay `present` and `withhold_replay`.
- `crates/application/src/services/wording_clarification.rs` -- view `stale`.
- `crates/web/src/routes.rs`, `crates/web/src/sharing.rs` -- server functions that evaluate and present for a viewer.
- `crates/web/src/ai_output.rs` -- `SharingAnswer`: an answer with no text draws reasons and note only, like the deletion form.
- `crates/wire/src/lib.rs`, `crates/application/src/ports/ai_session.rs` -- doc comments of `SourceDeletionRequested` and `withheld`.
- `e2e/deletion-dependents.spec.ts` -- assertions expecting the reason for a recipient and an Only-me holder.
- `crates/application/tests/deletion_dependents.rs`, `crates/server/tests/material_deletion_access.rs`, `crates/application/src/testkit/conformance/persistence/material_deletion.rs` -- readers other than the registrant.

## Tasks & Acceptance

**Execution:**
- [x] `crates/application/src/services/ai_impact.rs` and the sites above -- reader-aware presentation -- the reason is a fact only those who may ask about the deletion are told
- [x] `crates/web/src/ai_output.rs` -- text-less answers draw no empty disclosure -- the neutral form looks like any other revoked output
- [x] Rust tests (application, server, conformance) -- registrant and administrator told, other readers neutral, behaviour unchanged
- [x] `e2e/deletion-dependents.spec.ts` -- recipient and Only-me holder no longer read the deletion reason; the registrant and administrator do; `e2e/material-deletion.spec.ts` keeps proving an ordinary reader sees no deletion progress row
- [x] README, `docs/pilot-operations.md`, `deferred-work.md` -- the resolved decision

**Acceptance Criteria:**
- Given an output made from a requested original, when its registrant or a persisted administrator who can see it reads it (private read, shared content, summary, replay), then the text is absent and the reason `SourceDeletionRequested` is present.
- Given the same output, when a share recipient who may not ask about the deletion, or an Only-me holder, reads it, then no text is shown and the response and screen carry only the reason `SourceWithdrawn` and no sentence that names a deletion.
- Given any reader, when selecting, sharing or reusing that output, then it is refused exactly as before.
- Given an ordinary reader on S-05, when a deletion is requested, then no deletion progress row appears for them.

## Implementation Notes

- Route is full: one edit-only agent wrote the production change, the Rust tests, the e2e edits and the docs from this plan; the orchestrator compiled, formatted and ran everything.
- The neutral form is `SourceWithdrawn` (the established revoked-source reason, see `wording_clarification.rs`, `claim_drafts.rs`) rather than a new wire variant: no new field, label or count reaches an unauthorised reader, and the same UI sentences draw it.
- `AiImpact::evaluate` keeps its signature and meaning; behaviour sites (selection, sharing refusals, revoked drafts and questions, owner refresh checks) still read the full internal `stale`. Reader-facing sites use `evaluate_for_reader` and `shown_stale`.
- A test fixture note: every session of one `World` in `deletion_dependents.rs` shares one title and purpose content reference, so a test that needs two session owners builds one world each.
- e2e: `deletion-dependents.spec.ts` gained a fourth test (a persisted administrator and the registrant read the deletion reason of a received share, another member the neutral one, in English and Korean); `material-deletion.spec.ts` is unchanged and still proves an ordinary reader sees no deletion row or request control.

## Plan Change Log

## Review Triage Log

### 2026-12-17 — Review pass
- verdicts: 24 findings (blind 11, edge 10, gap 3) — high 0, medium 5, low 15, false 4, maybe-false 0 (intent-alignment lens: descriptive, not counted; its divergences are in the last row)
- findings:
  - `[low]` `[reject]` The claim that the neutral form is indistinguishable from an output whose source was withdrawn is not backed (blind) — the neutral form is the established revoked-source shape (no text, reason `SourceWithdrawn`); turns and summaries have no other text-less non-deletion form, so a withdrawn-source output that keeps its text is the only other one, and the epic's 2026-12-17 Assumption asks for "the same notice as other unavailable outputs", not byte equality with them; the docs state what the reader sees.
  - `[low]` `[reject]` "Source withdrawn" is not true for an Only-me holder or recipient (blind) — accepted trade-off of the epic's 2026-12-17 Assumption (no copy label, count or store message for those who may not ask); the operator sentence in `docs/pilot-operations.md` tells what to answer.
  - `[low]` `[reject]` A failed administrator read fails the reader's whole read (blind) — the policy stream is read from the same store as the snapshot, and 8.9's `material_read` propagates the same failure; degrading would hide a store fault, and the safe direction (neutral) is already what an unloaded list gives.
  - `[low]` `[patch]` The administrator list is read again for every shared item (blind) — `evaluate_for_reader` now reads it only when an output of the session traces to a visible original someone else registered; a per-call cache was not added (state for a pilot-size list).
  - `[medium]` `[patch]` `SharingAnswer` infers "withheld" from an empty answer shape and could hide a genuine stale answer whose notices live in `inaccessible_evidence_count` or `partial_perspective` (blind, edge) — the shape test now also requires a zero count and the default partial perspective, i.e. exactly `AiAnswerWire::withheld`; the render test still passes.
  - `[low]` `[patch]` The `ai_impact` unit test builds `told` by hand (blind) — `the_deletion_reason_is_told_only_to_the_registrant_and_a_persisted_administrator` already drives `evaluate_for_reader` on a real snapshot; `a_persisted_administrator_who_cannot_see_the_original_is_not_told` (Only-me original) was added for the visibility rule.
  - `[medium]` `[patch]` Changed surfaces had no test for a non-registrant (blind, gap) — replays (`present_result`, `withhold_replay`) and the breadth and depth and wording presenters are now asserted for a session owner who may not ask (`a_replayed_answer_names_the_deletion_only_to_a_session_owner_who_may_ask_about_it`, `the_presenters_tell_the_deletion_only_to_a_session_owner_who_may_ask_about_it`).
  - `[low]` `[patch]` The neutral form is not asserted in Korean (blind) — the administrator e2e test switches the member to Korean and asserts the Korean neutral reason and note and the absence of the deletion sentences and of `삭제`.
  - `[low]` `[patch]` The plan is unfinished and its Design Notes carry orchestration chatter (blind) — the chatter is removed and the plan is finalised in this run.
  - `[low]` `[patch]` The operations paragraph omits the registrant's visibility condition and any operator guidance, and the `SourceWithdrawn` doc comment is stale (blind) — paragraph, operator sentence and doc comment updated.
  - `[false]` `[reject]` A registrant's access is never rechecked (blind) — `told` requires `topic_decision` allowed and the original visible to the viewer, the 8.9 `Pending` gate; the Only-me test pins the rule for administrators on the same code path.
  - `[medium]` `[patch]` `SharingAnswer` shape heuristic (edge) — same defect as the blind finding above; one fix.
  - `[low]` `[reject]` One administrator read per listed share (edge) — see the patched read condition; no cache.
  - `[low]` `[reject]` The administrator list is not versioned against the snapshot (edge) — the same window exists in 8.9's progress read; it only changes whether a just-designated or just-removed administrator is told.
  - `[low]` `[patch]` `admin_candidates` read gate is wider than the outputs presented (edge) — gate narrowed as above.
  - `[false]` `[reject]` The `early` evaluation in `web/src/sharing.rs` can disagree with the later one (edge) — `withholds` depends on `deletion_derived` only, never on `told`.
  - `[low]` `[reject]` The default `sharing_policy_administrators` silently names no administrator (edge) — the documented fail-closed default; PG, Turso and memory override it and the e2e administrator test runs on both backends.
  - `[low]` `[reject]` `present_wording_clarifications` takes a caller-built impact (edge) — its only caller builds it with `evaluate_for_reader`; a caller with plain `evaluate` narrows to the neutral form.
  - `[false]` `[reject]` `ModelAnswer::withheld()` and `erased_turn_text` carry the deletion reason to a reader without `present` (edge) — every reader-facing path overwrites `stale` (`present`, `shown_stale`, the replay and sharing wires; checked by search), and the replay path is now tested.
  - `[false]` `[reject]` `shown_stale` passes the reason through when `deletion_derived` lacks the output (edge) — `stale` receives `SourceDeletionRequested` only for `deletion_derived` keys.
  - `[low]` `[reject]` The StaleNote sentence advises regenerating for an output withheld for good (edge) — it is the sentence every stale output carries, which is the point of the neutral form.
  - `[medium]` `[patch]` Replays by a non-registrant are untested (gap) — see the replay test above.
  - `[medium]` `[patch]` Breadth and depth and wording presenters are untested for a non-registrant (gap) — see the presenter test above.
  - `[low]` `[reject]` Per-share administrator reads (gap, other) — same as the edge finding.
- Intent-alignment lens: descriptive. It named five readings and that the diff implements the presentation-layer reading with the 8.9 authority rule (registrant or persisted administrator who can see the original), and that `material-deletion.spec.ts` is satisfied by existing assertions on the S-05 row, not by new ones. Both were run: `material-deletion.spec.ts` is in the PG and Turso runs below. It also noted the neutral form is compared with a withdrawn-source output by reason and sentence, not byte for byte (recorded above).

## Design Notes

**API:**
- `WorkbenchReadPort` (`ports/workbench.rs`): `async fn sharing_policy_administrators(&self) -> Result<SharingAdministrators, PortError> { Ok(SharingAdministrators::default()) }`; override it in `PgTopicStore`, `TursoTopicStore` and `MemoryCommitPort` by delegating to their existing `AccessReadPort::sharing_administrators` (use `<Self as ...>::` to avoid method ambiguity).
- `AiImpact` (`ai_impact.rs`) gains a `viewer` field, a `told: BTreeSet<Uuid>` of requested originals the viewer may ask about, and `admin_candidates: BTreeSet<Uuid>` (visible requested originals the viewer did not register). `evaluate(viewer, snapshot, session)` keeps its signature and meaning, filling `told` from the registrant rule only (also requires `AccessService::topic_decision(viewer, &snapshot.access).allowed` and the original visible to the viewer, as `allowed_materials`). New: `pub fn with_sharing_administrators(self, &SharingAdministrators) -> Self` (moves `admin_candidates` into `told` when the viewer is an administrator), `pub async fn evaluate_for_reader(viewer, snapshot, session, reads: &dyn WorkbenchReadPort) -> Result<Self, PortError>` (evaluates, and reads the administrators only when an output of the session traces to a candidate original; a failed read is the surface's own unavailable error, as for 8.9's `material_read`), `pub fn shown_stale(&self, output_id: Uuid) -> Vec<AiStaleReasonWire>` (`stale` with `SourceDeletionRequested` replaced by `SourceWithdrawn`, no duplicate, when the output is withheld and traces to no told original; otherwise equal to `stale`) and `present` assigning `shown_stale`. `stale`, `withholds`, `withheld`, `is_stale` stay the internal judgment.
- Reader-facing sites switch to `evaluate_for_reader` and `shown_stale`: `web/src/routes.rs` (private session read: turns, summaries, breadth and depth, wording, claim drafts), `web/src/sharing.rs` (both evaluations and `wire.stale`, withheld answer), `application/services/sharing.rs` (`reflect_stale` and the withheld answer in `content()`; preview, own shares and received shares all go through it), `ai_session.rs` (`present` replay and `withhold_replay`, whose withheld answer must carry `shown_stale`), `wording_clarification.rs` (view `stale`). Behaviour sites (`automatic_questions`, `claim_drafts` selection, `key_questions` `source_state`, `deletion_targets`, `expert_request`, `reuse_candidates`, owner refresh checks) keep `evaluate` and `stale`.
- `ai_output.rs` `SharingAnswer`: draw no disclosure and no body when the answer holds no text at all (no evidence, hypotheses, unknowns or follow-up), in addition to the existing deletion reason case.

The unauthorised form reuses the established "revoked source" shape (`SourceWithdrawn`, see `wording_clarification.rs`, `claim_drafts.rs`), so a reader cannot tell it from an output whose source was withdrawn. Told roots are computed once per evaluation: originals with a request that the viewer can see and registered, plus (after `with_sharing_administrators`) the visible ones the persisted policy lets an administrator ask about.

## Verification

**Commands:**
- `cargo fmt --all --check`, `cargo xtask verify`, `cargo xtask experience-check` -- expected: exit 0
- `cargo test -p ideapot-application`, `-p ideapot-server`, `-p ideapot-web --features server` deletion and sharing tests -- expected: pass
- e2e `deletion-dependents`, `material-deletion` (and any spec asserting the reason) on PG and Turso compose, with `check:helpers` and `typecheck` -- expected: pass

## Auto Run Result

- **Summary:** A deletion request is told only to a reader who may ask about it. The text of an AI answer or summary made from a requested original stays withheld for every reader; the reason `SourceDeletionRequested` goes only to a topic member who can see the original and registered it, or is a persisted workspace administrator (read from the store on each presentation, never from a client role). Every other reader (a share recipient, an Only-me holder, a member) gets no text and the single reason `SourceWithdrawn`, in private reads, summaries, shared content (preview, own and received shares), replays, wording suggestions and breadth and depth checks. Selection, sharing refusals, revoked drafts and questions keep the full internal judgment.
- **Files changed:** `crates/application/src/services/ai_impact.rs` (`evaluate_for_reader`, `with_sharing_administrators`, `shown_stale`, `present`; unit test), `crates/application/src/ports/workbench.rs` and the PG, Turso and memory stores (`sharing_policy_administrators`), `services/sharing.rs`, `services/ai_session.rs`, `services/wording_clarification.rs`, `crates/web/src/routes.rs`, `crates/web/src/sharing.rs`, `crates/web/src/ai_output.rs` (`SharingAnswer` draws a text-less answer as reasons only), doc comments in `crates/wire/src/lib.rs` and `ports/ai_session.rs`, tests in `crates/application/tests/deletion_dependents.rs`, `breadth_depth.rs`, `crates/server/tests/material_deletion_access.rs`, the persistence conformance `material_deletion.rs`, `e2e/deletion-dependents.spec.ts` (neutral assertions for the recipient and the Only-me holder; a fourth test for the administrator and registrant, in English and Korean), `README.md`, `docs/pilot-operations.md`, `deferred-work.md`, this plan.
- **Review breakdown (first pass):** patches 11 rows (5 medium, 6 low, five distinct defects), deferred 0, rejected 13 (4 false, 9 low), reasons in the log.
- **Follow-up review recommended:** false. Two mediums were patched (the `SharingAnswer` shape test and the missing non-registrant replay and presenter tests), none high; the patched paths were re-run.
- **Verification (after the last edit, logs under `/tmp/b813`):** `cargo fmt --all --check` exit 0; `cargo clippy --workspace --all-targets --features turso -- -D warnings` exit 0; `cargo xtask verify` exit 0 ("ALL GUARDS PASSED", Plan record hygiene PASS) and `cargo xtask experience-check` exit 0 (0 violations in 2779 scoped items); `cargo test -p ideapot-application -p ideapot-server -p ideapot-web --features ideapot-web/server` 156 `test result: ok` lines, 0 failed; persistence `material_deletion_conformance` on memory (application suite), Turso (`--features turso`) and PG (`--features pg -- --ignored`) ok; PG compose (`e2e` profile, project `ideapot-b81346135-pg`) and Turso compose (`turso-e2e`) with `check:helpers`, `typecheck` and their self-tests exit 0: `deletion-audit-flow`, `material-deletion`, `deletion-dependents` (4 tests), `sharing`, `ai-session`, `private-panel-usability` passed in the first run on both; `ai-stale`, `answer-reuse`, `breadth-depth` (and on Turso `wording-clarification`) failed in the first concurrent run only with Playwright artifact errors (both stacks wrote one shared `e2e/test-results`) and passed, 16 of 16, in a sequential rerun on each backend (exit 0, both stacks taken down).
- **Residual risks:** the neutral form is read as a withdrawn source by design (accepted trade-off of the epic's 2026-12-17 Assumption); a failed policy read fails that read like 8.9's progress read; the administrator list and the snapshot are separate reads (the 8.9 window); the e2e administrator case runs on a received share, while the private-panel and replay paths for an administrator are covered at the application level.

