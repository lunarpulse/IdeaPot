---
title: '12.31 Result placement, success lifetime and the empty proposal box'
type: 'feature'
ticket: '31'
created: '2026-12-08'
status: 'built'
baseline_revision: '840ee5d6f8105a5a9b46f39cfc8be28398debd95'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** (1) A success sentence that told the member their own record was made (`Statement recorded.`, `Shared.`, `Sharing stopped.`, `Mark as read` result, expert request sent, approval recorded, officialization, generated results, re-import) comes back after leaving and returning to the screen, and can outlive the change it described, so it reads as a current fact. (2) `Mark as read` puts its result after the whole list, away from the item the member acted on, and the page scrolls to the end of a long list. (3) The wording-proposal disclosure draws an empty bordered box when nothing is offered.

**Approach:** Decision S6=A (user, 2026-12-08). One lifetime rule for a success indication that is the member's own record: it ends on (a) a follow-up change by the member on that surface, (b) leaving and returning to the screen, (c) the topic version moving past the version the receipt belongs to (receipts without a version: only (a) and (b)). Failure, unknown outcome and resend controls are NOT success and keep their current lifetime. `Mark as read` keeps its read model: the result line stands where the item was (or beside the next surviving item), focus and announcement happen once. Only the empty wording-proposal box disappears.

## Boundaries & Constraints

**Always:** Failure, unknown outcome (retained request and its resend) and blocked reasons survive navigation and list changes exactly as today. Withdrawal/landing focus handoffs, late-response guards (a late response settles state but never steals focus from another screen) and the cancellable focus scope stay. The real form, blocked reasons, retained drafts, pending/unknown submission and the landing hook stay rendered; only the wrapper that has nothing in it goes. `Copied.` (copy status) and export results (number, digest, bytes) are not recorded-change receipts: unchanged. Generated-result notices (claim draft ready, wording suggestion ready) clear under the same rule but the generated records themselves stay. One outcome element and one focus request per `Mark as read` (also for mark-all and for a vanished item). Existing English sentences byte-identical; new messages (if any) through `Msg` with EN/KO, `EXAMPLES`, `example_index` (next 2343 after 12.29's 2342 if 12.29 used 2338-2342).

**Never:** Change `AttentionListWire` or the read model, wire, domain or server logic; treat a vanished item as proof of a recorded mark; clear a failure or unknown-outcome line on leave; remove the withdrawal landing while expiring its sentence; touch export bytes or Copied. Delete previous-generation files (D32).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Own record, same screen | statement recorded, nothing else | success line shown once with its landing focus | none |
| Follow-up change | member records or sends another change on the same surface | previous success gone, new state shown | none |
| Leave and return | navigate away and back (area change or route) | no success line; the record itself is in the list | none |
| Topic version moves | another member's change raises the topic version past the receipt's | success line gone | none |
| Failure / unknown | request fails or outcome unknown | message and resend stay across leave/return and rereads | unchanged |
| Empty proposal | decision present, untouched proposal | no empty bordered box; a touched draft, unknown/pending request, blocked reason, success or deferred landing still renders its content | none |
| Mark as read, middle item | long list, mark a middle item | one result line at that item, one focus, one announcement | failure keeps resend |
| Mark as read, first item / vanished item | first item or the item disappears after the reread | line beside the first/next surviving item, still one | none |
| Mark all read | mark-all control | one result at the control (not after a distant list end) | none |
| Late response | response arrives after the member went to another screen | state settles, no focus theft, no announcement on the other screen | none |

</intent-contract>

## Code Map

- `crates/web/src/form.rs` (`OnDemand`, `use_outcome_shown`, `FormDisclosure`, `FormDisclosureView`, `FormToggle` ~1415-1627): leave clears the success; empty wrapper omitted.
- `crates/web/src/agreement.rs`, `agreement_forms.rs` (officialization ~510-525, refinement, `ProposeWordingForm` ~455-477, offer rule ~423-450).
- `crates/web/src/sharing_preview.rs` (`Shared.`, `Sharing stopped.`), `expert_records.rs`, `data_processing_forms.rs`, `claim_drafts.rs`, `wording_suggestions.rs`, `materials.rs`/`online_material.rs`/`command.rs` (re-import).
- `crates/web/src/attention.rs` (`AttentionItem`, `AttentionSection`, `AttentionOutcome`, `MarkState`) and `section_scroll.rs` (focus scope).
- Rust tests migrate where they expect an away success to return (`form.rs` ~7280-7409, `attention.rs` ~3366-3422, `agreement_forms.rs` ~1971-1994).
- e2e: `support.ts` (`markRead` ~2939-2965, form outcome helpers ~178-184, ~2570-2584), specs asserting a success after leaving/returning: `private-panel-usability`, `assistance-panel`, `sharing`, `answer-reuse`, `private-revision`, `withdrawal`, `officialization`, `wording-refinement`, `data-processing-approval`, `attention-*`, `overview-decision-usability`; new `e2e/success-lifetime.spec.ts` (registered in `playwright.config.ts` and root `README.md`).

## Tasks & Acceptance

**Execution:**
- [ ] Success lifetime rule applied to every site in the Code Map (form disclosures and refinement, officialization, share/stop, expert records, approvals, generated results, re-import)
- [ ] `FormDisclosureView` drops its empty wrapper (offered false, no outcome, no pending landing, no blocked reason)
- [ ] `attention.rs` result beside the item (or next surviving), once-only focus and announcement, mark-all beside its control
- [ ] Rust tests migrated and added (lifetime per site, empty box SSR with positive controls, mark placement)
- [ ] e2e migrated and new `success-lifetime.spec.ts` (own record, follow-up change, leave/return, version raise, failure/unknown/resend survive, empty box positive controls, mark-read first/middle/vanished/mark-all with one outcome and one focus, held late response)

**Acceptance Criteria:**
- Given a success indication for the member's own record, when they leave and return, make a follow-up change, or the topic version passes the receipt's, then it is gone; a failure or unknown outcome and its resend stay.
- Given a decision with an untouched proposal, then no empty box is drawn; each content-bearing state still draws.
- Given a long list, when the member marks an item read, then exactly one result line stands at that item with one focus and one announcement, and a late response never moves focus to another screen.
- Given both stacks, experience-check passes and the full e2e passes.

## Implementation Notes

## Plan Change Log

- `OnDemand::left()` clears the success and `committed()` never draws a confirmation received while away, so every `FormDisclosure` user follows the rule; tests in artifact/concept/impact/topic-screen suites that pinned the old away-confirmation draw were migrated.
- New `success_lifetime.rs` (presence, topic-version expiry and panel-open helpers) for frame-owned receipts (sharing, expert, claim draft, wording suggestion, re-import).
- Mark as read: the outcome stays one element but is drawn inside the marked item's `li` (next/previous surviving item, then beside the mark-all row, then after the list); origin lives in `MarkState`.

## Review Triage Log

- Sharing receipts survive route changes inside one area: **patch** (route-keyed departure).
- Panel-originated sharing success waits for the panel to reopen: **patch** (closing clears success).
- Share and stop receipts both shown for one item: **patch**.
- Claim-draft ready and sent-expert notices only watch panel-open: **patch** (also departure).
- Official receipt stamped with the read's version: **patch** (the record's own topic version).
- Expert receipt expiry kept in the volatile list component (a live reset can re-stamp an expired notice): **reject** -- low probability (needs a reset between the answer and expiry) and the fix moves expiry stamps into frame state; recorded as residual risk.
- Focus lost if the marked item vanishes after the focus landed: **reject** -- marked items stay listed as `Read` (read model unchanged); a removal needs another member's action and the browser then falls back to the document; the vanished-item placement is covered by Rust tests.
- Two browser assertions still required the old lifetime (`impact-area`, `relation-list`): **patch**.
- Mark-all placement test could not tell old from new layout: **patch** (adjacency to the control row where deterministic).

## Design Notes

## Verification

**Commands:**
- `cargo fmt --all --check`; workspace clippy; wasm clippy (`--features web`); `cargo test -p ideapot-web --features server --lib`; `cargo xtask experience-check`; `cargo xtask verify` -- expected: pass
- Full e2e on PG and Turso via the verify-browser runner -- expected: all pass

## Auto Run Result

**Built.** A success sentence that is the member's own record now ends on a follow-up change, on leaving and returning (route/area change, panel close for panel-originated receipts) and, where the receipt has a version, when the topic version moves past it; a success confirmed while away is never drawn (the record still lands). Failure, unknown outcome and resend, blocked reasons, retained drafts, `Copied.` and export results are unchanged. The empty wording-proposal wrapper is no longer drawn; `Mark as read` draws its single outcome inside the marked item's list item (next/previous surviving item, then beside the mark-all row, then after the list), focus and announcement once, and a late response draws and focuses nothing on another screen.

**Verification (after the last edit):**
- `cargo fmt --all --check`, workspace clippy, wasm clippy (`--features web`), `cargo test -p ideapot-web --features server --lib` (1446 passed), `cargo xtask experience-check` (0 violations), `cargo xtask verify` (all guards passed).
- Full e2e after the last edit: PG 315 passed, Turso 315 passed (new `success-lifetime.spec.ts` included).

**Residual risks:** the expert receipt's version stamp lives in the volatile list component (a live reset can re-stamp an expired notice); the wording-suggestion ready line still ends only on unmount; a vanished marked item after focus landed loses focus to the document (marked items stay listed as `Read`, so it needs another member's action); the vanished-item placement and the form-sent expert in-flight path are covered by Rust tests only; the mark-all adjacency e2e depends on holding the reread; real screen-reader speech (single announcement) is not measured (12.32, 14.10/13.9).

