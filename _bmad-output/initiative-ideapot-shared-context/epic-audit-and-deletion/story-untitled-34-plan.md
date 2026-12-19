---
title: '8.34 현재 권한에 맞게 자료 명령과 삭제 진행 응답을 제한한다'
type: 'bugfix'
ticket: '34'
created: '2026-12-18'
status: 'done'
baseline_revision: '5aceaeaf3eed142d44c049b32724e40b062a9d36'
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
  - '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-audit-and-deletion/story-untitled-33-plan.md'
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** Three places answer a reader by a stale or too-narrow entitlement. (A5) `ReportMaterialAccessLost` and `WithdrawMaterial` (`workbench.rs`) accept the ID of a material whose deletion was requested for a member who cannot open it (visibility only), validate the reason first and append an event; an unknown ID is `NotFound`. (A6) `read_progress` and `retry_removal` (`deletion_progress.rs`) authorize only before the removal and retention reads, so a reader whose membership or administrator grant was revoked meanwhile still receives the stage and reasons. (A9) After the registrant requests deletion of a shared private material, `own_shares` puts an English placeholder title and body into the sent-share list; the Korean list shows it verbatim as the user's excerpt.

**Approach:** The two material commands refuse a text-blocked material with the same `NotFound` as a missing ID before any reason validation; both progress paths re-check the reader's entitlement (the `Pending` gate) after the judgment and return `NotFound` when it is gone; the sent share of a text-blocked material is delivered as a closed unavailable state (no English copy, no title or body) and the web renders the catalog's sentence in the reader's language.

## Boundaries & Constraints

**Always:**
- Failing-first per finding (A5, A6, A9): a test that fails on the current code before its fix. A finding that does not reproduce is recorded `refuted` with the observed command result, ledger, response or two-language render, and that change is not made.
- A5: for a material whose deletion was requested, report-access-lost and withdraw by a reader without the right to ask (and by the registrant, as the existing revise/cite refusals) return exactly what an unknown ID returns, whatever the reason text (valid, empty); the event count does not grow; the same commands on a usable material and the registrant's/administrator's own deletion request stay as they are.
- A6: when the registrant's membership or the administrator grant that entitled the reader is revoked while the judgment is read (retention read), `read_progress` and `retry_removal` return `NotFound` and no stage or reason; a reader who stays entitled gets the same request's judgment. The removal itself stays idempotent and unchanged.
- A9: a text-blocked material's sent share carries no original title/body and no English product sentence on the wire: a closed unavailable state, rendered by the catalog's sentence in Korean and English; other shares' excerpts and the AI-summary placeholder are unchanged.

**Never:**
- No change to behavior outside these commands, progress reads and the sent-share list; no migration; no new deletion-specific count. Do not start another ticket.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| A5 blocked | member reports access loss / withdraws a requested material, reason valid or empty | same `NotFound` as an unknown ID, no event | n/a |
| A5 usable | same commands on an ordinary material | accepted as before | existing errors |
| A6 revoked | membership removed or admin grant revoked during the retention read | `NotFound`, no stage/reasons, for read and retry | n/a |
| A6 still entitled | other entitled reader, same request | judgment returned | n/a |
| A9 sent share | registrant requests deletion of a shared material; sharer lists sent shares in ko and en | closed unavailable state; catalog sentence in the language; no title/body | n/a |

</intent-contract>

## Code Map

- `crates/application/src/services/workbench.rs` -- `WithdrawMaterial | ReportMaterialAccessLost` arm (~l.3415): check `material.text_blocked()` right after `allowed` (like the revise arm ~l.3269), before `malformed` and `required(&reason)`. `usable_material`, `MaterialRefs::text_blocked`.
- `crates/application/src/services/deletion_progress.rs` -- `request_of` gate (`material_read` -> `Pending`), `judge`, `read_progress`, `retry_removal`: after `judge`, re-run the gate and `NotFound` when it no longer passes.
- `crates/application/src/services/sharing.rs` -- `own_shares_reflected` (~l.1010): the text-blocked branch; `crates/wire/src/sharing.rs` `OwnShareWire`.
- `crates/web/src/sharing_preview.rs` -- `own_share_line`/`excerpt`; catalog `crates/web/src/i18n.rs` (enum, list, id table), `i18n/en.rs`, `i18n/ko.rs`, new `<8.34>` section after `</8.9>`; `crates/web/src/locale_ssr_tests.rs` (`SharesScreen`).
- Tests: `crates/application/tests/material_deletion.rs` (`World`, `racing`, `send`, `delete`), `crates/application/tests/deletion_progress.rs` (`World`, `ports`, tracker `MemoryRetention`), `crates/web/src/locale_ssr_tests.rs`.
- Do not change: AI-summary placeholder, `deletion_requestable_by`, received-share handling.

## Tasks & Acceptance

Stage rule: Stage 1 (tests only, red runs recorded in `## Implementation Notes`) then Stage 2 (production). The orchestrator runs every compiler and test.

**Execution:**
- [ ] Stage 1: `current_entitlement_*` tests (A5, A6, A9 application JSON) and the `sent_share_unavailable_*` web render test.
- [ ] Stage 2: A5 guard; A6 re-gate; A9 closed state + catalog sentence.
- [ ] Docs: `_bmad-output/initiative-ideapot-shared-context/deferred-work.md` new 8.34 section; any doc claim that no longer matches.

**Acceptance Criteria:**
- Given a requested material, when a member reports access loss or withdraws it with a valid or empty reason, then the result equals the unknown-ID result and no event is appended.
- Given a revoked membership or grant during judgment, when progress is read or removal retried, then `NotFound`; a still-entitled reader gets the judgment.
- Given a blocked sent share, when rendered in ko and en, then only that language's sentence appears and neither the original title/body nor the other language.

## Implementation Notes

Stage 1 (tests) and Stage 2 (production) were written by blocking child `omp -p` processes (read/edit/write/grep/glob, no skills/rules/context files; prompts `/tmp/b834/p-*.txt`, outputs `/tmp/b834/*.out`). The orchestrator ran `cargo fmt --all` and every compile/test; ambient `RUST_LOG=debug` was overridden with `RUST_LOG=warn RUST_BACKTRACE=0`, `CARGO_TARGET_DIR` inherited. Red runs on the unchanged production code:
- A5/A6: `cargo test --no-fail-fast -p ideapot-application --test material_deletion --test deletion_progress current_entitlement` exit 101 (log `/tmp/b834/red-app.log`): `deletion_progress` 3 failed / 1 passed (the control where the continuing administrator keeps the answer) — membership removal and administrator revocation during the retention read still returned the stage and reasons for both `read_progress` and `retry_removal`; `material_deletion`: the access-loss report by an ordinary member on a requested material returned `Ok` (an event appended) while an unknown ID is `NotFound`; the usable-material control passed. Confirmed.
- A9: the application test (`/tmp/b834/red-app-a9.log`) found the sent share serialized with `"title":"Unavailable material"` and the English body; the web render test (`/tmp/b834/red-web.log`, `cargo test -p ideapot-web --features server sent_share_unavailable`) exit 101: the Korean line was `자료: The original text of this material is no longer available. — observer와 공유함`. Confirmed. (A first draft of the application test scanned the other share's identical body too; the orchestrator limited the scan to the blocked share before the red run.)
Production: the withdraw/report-access-lost arm returns `NotFound` for a `text_blocked` material before the malformed check and reason validation; `deletion_progress::gate_passes` (the `material_read` -> `Pending` gate) runs again after `judge` in `read_progress` and `retry_removal`; `OwnShareWire.unavailable: Option<OwnShareUnavailableWire>` (`MaterialText`) with empty title/body for a text-blocked sent share; `own_share_line` shows `Msg::OwnShareMaterialUnavailable` (id 2551) in that case. The Korean sent-share change is covered by the SSR render test in both languages; no browser spec asserted the placeholder, so no compose e2e was run.

## Plan Change Log

## Review Triage Log

### 2026-12-18 — Review pass
- verdicts: 21 findings — high 0, medium 2, low 14, false 5, maybe-false 0 (blind 9 + edge 6 + verification-gap 1 + intent 5; the intent lens reports no severity, its rows are graded here)
- reviewer note: four lenses ran as blocking child `omp -p` processes (read/grep/glob only, no skills, rules, context files or session), launched in one message with the step file's prompts; diff `/tmp/b834/diff.patch` (28 kB, plan excluded), outputs `/tmp/b834/rev-*.out`.
- findings:
  - `[low]` `[reject]` blind 1 (module docs say nothing is read or written, but `judge` runs before the second gate and `retry_removal` removes first): the sentence is about a reader who fails the first gate, which still reads and writes nothing; `judge` only reads, and the removal is the idempotent system step of an already-accepted request the reader was entitled to start.
  - `[low]` `[reject]` blind 2 (the re-check narrows the window, a revocation after it still gets the answer): the ticket asks for the entitlement at return time; no check can close the window between the last read and the wire.
  - `[low]` `[reject]` blind 3 (second `material_read` costs a fold; a transient gate error replaces a valid judgment; a failed judge is masked by a denial): failing closed is the point; one extra snapshot read per progress call, no measured cost.
  - `[medium]` `[patch]` blind 4 (the application test never asserts `unavailable`, the web depends on it; same as gap 1): added `unavailable == Some(MaterialText)` for the blocked share and `None` for the other share in `current_entitlement_a_requested_private_share_...`.
  - `[false]` `[reject]` blind 5 (other `OwnShareWire` consumers show a blank material): `own_share_line` is the only reader of `content`; the stop dialog uses only `recipients` (grep over `crates`).
  - `[low]` `[reject]` blind 6 (no serialization test of the new field; spacing): serde attributes are the file's existing pattern (`default`/`skip_serializing_if`); the file has no blank lines between items.
  - `[low]` `[reject]` blind 7 (second `fold.materials.get` beside the existing one; maybe a shared path with the `Pending` gate): the arm is only `WithdrawMaterial | ReportMaterialAccessLost`; the neighboring lookup is the existing malformed check, merging is cosmetic.
  - `[false]` `[reject]` blind 8 (more locales; catalog completeness): the catalog has `en` and `ko` only; `examples_cover_every_variant_exactly_once` and the other all-message tests ran in `cargo xtask verify`.
  - `[low]` `[patch]` blind 9 (the revoking tracker could silently not run, making the continuing-reader cases vacuous): `RevokingTracker::spent()` is asserted inside `judged` after every call.
  - `[low]` `[reject]` edge 1 (race after the second gate): same as blind 2.
  - `[low]` `[reject]` edge 2 (removal runs for a caller revoked between the first gate and `remove`): same as blind 1; the removal is idempotent and belongs to the accepted request.
  - `[low]` `[reject]` edge 3 (no `Confirmed`-stage case for the new gate): the gate is independent of the stage; both stages run through the same line.
  - `[low]` `[reject]` edge 4 (blocked and malformed now `NotFound` instead of `Unavailable`): intended, the ticket wants the same answer as an unknown ID before anything else; the revise arm shows the existing text-blocked refusal.
  - `[false]` `[reject]` edge 5 (old server omits the field, blank line): server and web are built and deployed together (the web crate's server functions); `default` keeps old payloads parseable.
  - `[low]` `[patch]` edge 6 (no docs hunk in the diff): the Docs task is written in this run (`deferred-work.md` 8.34 section and the two `Msg` range claims).
  - `[medium]` `[patch]` gap 1 (server output `unavailable` unasserted, a regression to `None` passes both tests): see blind 4.
  - `[false]` `[reject]` intent a (a broader reading would cover every material command): the other commands that use a material already refuse a text-blocked one (`revise`, cite, objection arms and tests).
  - `[low]` `[reject]` intent b (`retry_removal` still removes before the second gate): see edge 2.
  - `[low]` `[patch]` intent c (no test connects the server's blocked share to the web line): the new assertion on the server's `unavailable` plus the SSR test on the same wire value is the contract between them.
  - `[low]` `[reject]` intent d (an older client ignoring the field would show an empty line): see edge 5.
  - `[false]` `[reject]` intent e (the registrant is refused like the unauthorized reader): intended and already how the revise and cite refusals treat the registrant.

## Verification

**Commands:**
- `cargo test -p ideapot-application --test material_deletion --test deletion_progress current_entitlement` -- expected: pass
- `cargo test -p ideapot-web --features server sent_share_unavailable` -- expected: pass
- `cargo xtask verify` -- expected: exit 0

## Auto Run Result

- Summary: the withdraw/report-access-lost commands refuse a deletion-requested material exactly like an unknown ID (before reason validation, no event); `read_progress` and `retry_removal` re-check the reader's `Pending` entitlement after the judgment and return `NotFound` instead of the stage and reasons; a text-blocked sent share is delivered as the closed state `OwnShareWire.unavailable = MaterialText` with no title/body and rendered by the catalog's sentence (`Msg::OwnShareMaterialUnavailable`, 2551) in Korean and English.
- Files changed: `crates/application/src/services/workbench.rs` (A5 guard); `crates/application/src/services/deletion_progress.rs` (`gate_passes`, re-gate after `judge`); `crates/application/src/services/sharing.rs` (blocked sent share: empty title/body + `unavailable`); `crates/wire/src/sharing.rs` (`OwnShareWire.unavailable`, `OwnShareUnavailableWire`); `crates/web/src/sharing_preview.rs`, `crates/web/src/i18n.rs`, `i18n/en.rs`, `i18n/ko.rs` (line and catalog sentence); tests `crates/application/tests/material_deletion.rs`, `crates/application/tests/deletion_progress.rs`, `crates/web/src/locale_ssr_tests.rs`; `_bmad-output/initiative-ideapot-shared-context/deferred-work.md`.
- Findings: A5, A6, A9 each confirmed by a failing test on the unchanged code and fixed (none refuted).
- Review: 21 findings; patch rows 5 (blind 4 + gap 1 medium, one root cause: assert the server's `unavailable`; blind 9: assert the revocation ran; edge 6: docs; intent c: covered by the first), none deferred, 16 rows rejected with the reasons in the triage log. Patched counts: medium 2 rows, low 3 rows. `followup_review_recommended: false` (no `high` patched, fewer than two distinct `medium` entries).
- Verification (`RUST_LOG=warn RUST_BACKTRACE=0`, inherited `CARGO_TARGET_DIR`): red on the unchanged code `cargo test --no-fail-fast -p ideapot-application --test material_deletion --test deletion_progress current_entitlement` exit 101 (`/tmp/b834/red-app.log`) and `cargo test --no-fail-fast -p ideapot-web --features server sent_share_unavailable` exit 101 (`/tmp/b834/red-web.log`); green after the fix: the same application command exit 0 (re-run after the review patches; 4 + 3 tests), the same web command exit 0 (`/tmp/b834/g-web.log`), `cargo fmt --all` clean, `cargo xtask verify` exit 0 in 145 s (`/tmp/b834/xtask.log`, "ALL GUARDS PASSED"). The Korean sent-share change needs no browser: SSR render test in both languages; no compose e2e was run.
- Residual risks: the entitlement re-check narrows but cannot close the window between the last read and the response; `retry_removal` still runs the idempotent removal on the first gate's authority; the AI-summary sent-share placeholder is still English product copy (not in this ticket).

## Follow-up Correction (2026-12-19)

**What was wrong:** the A5 guard refused a deletion-requested material for everyone, the registrant included (triage row "intent e" above, rejected as "intended"). That broke the 8.4 contract and 8.8's trace tests: after the request, the registrant's access-loss report and withdrawal are each their own recorded fact that neither lifts nor adds to the request. `cargo test -p ideapot-application --test deletion_connectors what_happens_at_the_source_after_the_request_neither_lifts_nor_adds_to_it` failed with `NotFound` at those steps. 8.34 ran only the `material_deletion` and `deletion_progress` filters, and `cargo xtask verify` does not run `deletion_connectors`, so it was missed.

**Decision:** A5's leak is an ordinary member who cannot open the requested text: the command confirmed the material exists and appended an event. The guard now refuses (same `NotFound` as an unknown id, before reason validation, no event) only when the text is blocked and the caller is not the material's registrant (`registration.registered_by`). The registrant's two commands succeed and append one fact each; the deletion trace and request count are unchanged. Revise and cite keep refusing the registrant as before (they read the text). The "registrant is refused like the unauthorized reader" reading in the A5 acceptance line and triage row `intent e` is superseded for these two commands only.

**Evidence:** `material_deletion` test `current_entitlement_material_commands_on_a_requested_material_answer_as_an_unknown_id` still asserts the member refusal (it fails if the member guard is removed); new test `current_entitlement_the_registrant_still_reports_and_withdraws_after_a_deletion_request` asserts the registrant's report and withdrawal succeed, append one event each and add no request. The `deletion_connectors` test above passes again. Commands and exit codes are in the commit message report.
