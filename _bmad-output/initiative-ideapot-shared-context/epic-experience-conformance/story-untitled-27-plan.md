---
title: '12.27 Understanding-check journey and re-check link'
type: 'feature'
ticket: '27'
created: '2026-12-08'
status: 'built'
baseline_revision: 'e9488ee2c20a99a3621a4efb416edc9afaa0e9bd'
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

**Problem:** The understanding check shows every public key question and every private question at once; an empty or `?` question text has no fallback, the area opens with the member-state table instead of the member's own summary and next action, and the decision banner's `Re-check now` is always a `<button>` even when it only navigates to the understanding step.

**Approach:** Decision S2=A (user, 2026-12-08): show the check one question at a time with prev/next, keep every key question in the alignment computation (display-only fallback for an empty or `?`-only question text), put the member's understanding summary and first action at the top of the area, and render `Re-check now` as a real link when it navigates to the understanding step (button only when it opens the statement form in place).

## Boundaries & Constraints

**Always:** The server stays authoritative: the request built by `CheckSpec` is unchanged (every posed question id, in order, answers/unclear marks/private marks/reason); no domain, wire, event, application, adapter or server change. Drafts (answers, unclear marks, private answers and marks, reason, stance, statement draft) survive prev/next, area navigation and rereads exactly as today. Visibility permissions, detailed records, history and the impact route stay on the area. No question text of a hidden/unauthorized item appears. Existing English sentences stay byte-identical except where this plan changes them; new sentences go through `Msg` with EN and KO. Existing a11y/experience-gate rules hold (one `h1`, labelled controls, focus lands once, no `#[allow]`, no `serde_json::Value`).

**Never:** Change the alignment rule or treat a `?` *answer* as blank (a nonblank answer counts on the server). Hide an empty or `?` question from the check or drop its id. Delete previous-generation files (D32). Weaken or delete existing e2e/unit assertions to pass; migrate them (role-aware) instead. Add behavior-tracking instrumentation.

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Zero questions | no public question, no current private set | check blocked exactly as today (add-key-question action first); no pager | unchanged |
| One question | one public (or one private) question | single page: question, answer, unclear mark, reason, submit; no pager chrome | server refusal as today |
| Many questions | n >= 2 public (+ private) | one question visible at a time with "Question i of n", `Previous question`/`Next question` (type=button, no submit); reason + submit only on the last step; hidden steps are not in the accessibility tree or Tab order | submit sends all ids |
| Empty / `?` question text | question text blank after trim or only `?` | label shows a catalog fallback ("Question without text"), the id stays in the request | none |
| Draft preserved | type answer, mark unclear, go Next then Previous | values unchanged; submit result equals server verdict for the same answers | none |
| `?` / blank / "I don't understand" answers | answer `?`, blank, or unclear checked | request identical to today's; displayed outcome equals server verdict (held for missing/unclear, `?` counts as an answer) | held shown as today |
| Re-check, understanding due | banner offered, understanding not aligned | `#decision-recheck` is a link (role=link) to the understanding area that opens the check (or add-key-question) form on ordinary click | modified click opens the area only |
| Re-check, aligned | already aligned, statement offered | `#decision-recheck` stays a button that opens the statement form in place and focuses it | none |

</intent-contract>

## Code Map

- `crates/web/src/understanding_forms.rs` -- `CheckFormView` (~833-902) renders all questions; `CheckDraft`/`CheckSpec` (~190-405) hold drafts and build the unchanged request; `go_to_step` (~626-655), `UnderstandingStepLink` (~657-691) is the real-link primitive to reuse; tests ~1270-1315, ~1820-1874.
- `crates/web/src/understanding.rs` -- area composition (~170-316: member-state table, permissions, public questions, private context, check form/record, stance); `CheckRecord` (~324-416) shows recorded outcome; tests ~969-1040, 1350-1384, 1490-1535.
- `crates/web/src/agreement.rs` -- `DecisionChangeBanner` (~868-932), `recheck_step` branches; tests ~1918-1959, 2071-2178, 2248-2310. `agreement_forms.rs:1326` already uses `UnderstandingStepLink`.
- `crates/web/src/i18n.rs`, `i18n/en.rs`, `i18n/ko.rs` -- new `Msg` variants, `Msg::EXAMPLES`, `example_index` (next index after 2325); exhaustive EN/KO arms.
- `crates/web/src/controls.rs` (~137-149) -- checkbox control; do not change its behavior.
- `crates/application/src/services/understanding.rs`, `crates/domain/src/alignment.rs` -- server alignment verdict: READ ONLY.
- e2e: `e2e/support.ts` (`expectDecisionOrder` ~3175, `recheckNow` ~3229, `checkUnderstanding` ~3328); specs `alignment-stance.spec.ts` 58-113, `individualized-questions.spec.ts` 300-350, `epic-facilitation-depth.spec.ts` 295-324, `alignment-consensus.spec.ts` 227-237, `overview-decision-usability.spec.ts` 179-191, 400-460, 550-625, `invariant-impact.spec.ts` 96-109, `kf2-demo.spec.ts` 261-274, `withdrawal.spec.ts` 140-144, `stale.spec.ts` 172-213, `experience-gate.spec.ts` 23-51.

## Tasks & Acceptance

**Execution:**
- [ ] `crates/web/src/understanding_forms.rs` -- one-question-at-a-time check pager (public then private questions, then final reason/submit step), display-only fallback label for blank/`?`-only question text, drafts untouched; unit tests for 0/1/many, fallback, draft preservation across prev/next, request equality -- S2=A
- [ ] `crates/web/src/understanding.rs` -- member's understanding summary (existing outcome wording) and first action (check / add key question / open statement as today) at the top of the area, above the member-state table; the table, permissions, records and history unchanged below -- S2=A
- [ ] `crates/web/src/agreement.rs` -- `#decision-recheck` renders `UnderstandingStepLink` (same id, same ordinary-click form opening and focus) for the understanding branch, keeps the `<button>` for the in-place statement branch -- S2=A
- [ ] `crates/web/src/i18n.rs`, `i18n/en.rs`, `i18n/ko.rs` (+ `locale_ssr_tests.rs`, `a11y_shell_keyflow_tests.rs` fixtures if they break) -- messages: step indicator, previous/next question, fallback label (EN+KO)
- [ ] `e2e/support.ts` and the specs listed in the Code Map -- role-aware recheck helper (link vs button), pager-aware `checkUnderstanding`/two-question flows; new spec `e2e/understanding-journey.spec.ts` covering 0/1/many questions, empty and `?` question text, `?`/blank/unclear answers vs server verdict, prev/next draft preservation, link vs button distinction, EN and KO

**Acceptance Criteria:**
- Given 2+ key questions, when the member moves Next/Previous, then every typed answer, unclear mark, private answer/mark and reason is unchanged and the submitted request and the shown outcome equal the server's verdict for the same inputs.
- Given a blank or `?`-only question text, when the check is shown, then it has the fallback label and is still part of the request.
- Given the decision banner with the understanding due, when it is shown, then `#decision-recheck` has role link; given aligned with a statement offered, then it has role button and opens the statement form in place.
- Given EN and KO and PG and Turso, then the whole-page experience gate and the a11y shell tests pass and the visible summary keeps its limits (summary only; details, visibility and permissions stay on the area).

## Implementation Notes

### Rust tasks done (understanding_forms.rs, understanding.rs, agreement.rs, i18n) — DOM contract for the e2e agent

Not run (no cargo in that pass); the orchestrator's build and tests are the first check.

**Check form** (`CheckFormView`; base `check-understanding`; opener button `#check-understanding-toggle`, region `#check-understanding-form`, `form#check-understanding-form-element`):

- Questions are the topic's key questions in read order, then the member's current private questions. `n = public + private`.
- `n <= 1` (zero blocked as today, one public, one private): no pager chrome, no `hidden` step; reason and submit are shown as before.
- `n >= 2`: one question step visible at a time. Every other step stays in the DOM with the `hidden` attribute (not visible, not in the accessibility tree, not tabbable; field ids and values are unchanged). Locators must act on the visible step (move with Next/Previous first); a Playwright `fill` on a hidden step times out.
  - Step indicator: `p#check-understanding-step`, `role=status`, text `Question {i} of {n}` (KO `질문 {n}개 중 {i}번째`). Starts at 1; absent when `n <= 1`.
  - Pager group: `div#check-understanding-pager`, `role=group`, accessible name `Question navigation` (KO `질문 이동`).
  - `button#check-understanding-previous`, name `Previous question` (KO `이전 질문`), `type=button`; present only when step > 1.
  - `button#check-understanding-next`, name `Next question` (KO `다음 질문`), `type=button`; present only when step < n.
  - A click moves the step and asks focus for the new step's first field (`#check-understanding-answer-{i}` or `#check-understanding-private-answer-{j}`).
  - Pager buttons sit after the (visible) fields and the reason, before the submit button; they never submit.
- Final step = the last question's step (there is no extra reason-only step): `textarea#check-understanding-reason` (label `Reason`) is visible only there and `button#check-understanding-submit` (name `Check understanding`, same as the form's name and opener) exists only there. On earlier steps the submit button is absent from the DOM and the reason is `hidden`. With `n <= 1` both are always shown.
- Fields (ids unchanged): public `#check-understanding-answer-{i}` (label = question text), unclear `#check-understanding-unclear-{i}` (label `I don't understand this question`, accessible name `I don't understand this question: {label}`); private `#check-understanding-private-answer-{j}` (j = index inside the private set), marks `#check-understanding-mark-{j}-{k}-understood|disagree`, group `#check-understanding-private` (hidden unless a private step is current).
- Fallback label: a question text that is blank after trim or only `?` (also `？`) is labelled `Question without text` (KO `내용 없는 질문`) in its answer label and in the unclear checkbox's accessible name; its id is still in the request (a `?` answer counts, a blank unmarked one is left out as before).
- Request, drafts, `CheckSpec` and the server verdict are unchanged; the pager is a local signal (resets to step 1 when the form is remounted, drafts do not).

**Summary block** (understanding area, first element, above the member table): `section#understanding-summary` labelled by `h2#understanding-summary-heading` (`Where you stand`, KO `내 현재 상태`). It holds:

- the latest check's existing outcome sentence (`Aligned at Topic v{n}.` / `Not aligned yet at Topic v{n}: {k} key question(s) unanswered or marked as not understood.`) or `You have not checked your understanding yet.`, plus `Recorded for Topic v{a}; the topic is now at v{b}.` when the latest check is older. The outcome and recorded-for sentences now appear twice on the area (summary and the record below): scope locators to `#understanding-summary` or `[data-latest="true"]`.
- the first action, `a#understanding-next-action` (role `link`), exactly one of: nothing to check against → `Add a key question` (opens `#add-key-question-form`); understanding not aligned/current → `Check your understanding at Topic v{n}` (opens `#check-understanding-form`); aligned and the decision offers a statement to the viewer → `Record your statement` (goes to the decision area and opens `#record-statement-form`). Absent when aligned and no statement is offered. Both step links use `UnderstandingStepLink`: an ordinary click goes through the router and focuses the form's first field; a modified click is the browser's own and opens nothing.
- the existing buttons (`#add-key-question-toggle`, `#check-understanding-toggle`) and all records, visibility panel, history and impact link are unchanged below. Same-named controls differ by role (link in the summary, button in the forms).

**`#decision-recheck`** (decision banner): `a#decision-recheck` (role `link`, name `Re-check now`, href `/topics/{id}/understanding`) when the understanding step is due (check not aligned at the current version, or no key question); an ordinary click opens `#check-understanding-form` (or `#add-key-question-form` with nothing to check against) on the understanding area and focuses its first field. `button#decision-recheck` (role `button`, same name) only when the viewer is aligned and a statement is offered: it opens `#record-statement-form` in place and focuses it. No element when neither applies.

Rust tests added: `understanding_forms.rs` (fallback predicate and label, 0/1/many pager, Next/Previous click with draft and request equality, `?`-text question in the request), `understanding.rs` (summary order and actions per state, KO, area record-id scan keeps the topic's own id out), `agreement.rs` (link vs button), `locale_ssr_tests.rs` (KO pager/fallback/summary and recheck link). Changed existing assertions: `understanding.rs` private-check form (`role=` now allows the pager's status and group), `agreement.rs` `>Re-check now</button>` → `>Re-check now</`.

## Plan Change Log

## Review Triage Log

### 2026-12-08 — Review pass
- verdicts: 2 findings — high 0, medium 0, low 2, false 0, maybe-false 0
- `understanding_forms.rs` pager clamp (low): patch. The displayed step was clamped but the stored step was not, so a question set that shrinks and grows again jumped to the old step. Fixed by writing the clamp back with `use_effect(use_reactive!(|last| ...))`; unit tests, clippy, wasm gate and full e2e rerun after the patch.
- private answers and marks across Previous/Next not exercised end to end in the new spec (low): reject. The private questions are steps of the same pager over the same frame-owned draft stores; the Rust pager test carries private drafts through Next/Previous into the request, and `individualized-questions` and `epic-facilitation-depth` (migrated, not weakened) enter private answers and marks through the pager and assert the submitted outcome on both backends. A private-set fixture in the new spec would duplicate that setup.

## Design Notes

Pager state is a local signal (current step index) in the check form; drafts stay in the frame-owned stores so area navigation and rereads keep them. Hidden steps use `hidden` (not removed) so field ids and server-field error linkage stay stable. Server field errors for a hidden step move the pager to the step that owns the field. The `?` *answer* stays an answer (server counts nonblank); only the question *label* gets a fallback.

## Verification

**Commands:**
- `cargo fmt --all --check`; `cargo clippy --locked --workspace --all-targets --features ideapot-adapters/pg -- -D warnings`; wasm clippy and build of `ideapot-web`; `cargo test --locked -p ideapot-web --features server --lib`; `cargo xtask experience-check`; `cargo xtask verify` -- expected: all pass
- Full e2e via `~/.local/state/ideapot/runners/verify-browser.sh` on PG and Turso -- expected: all pass

## Auto Run Result

**Summary.** The understanding check shows one question at a time (public questions, then the member's private ones) with `Question i of n`, `Previous question` / `Next question`; the reason and submit button are on the last step. A blank or `?`-only question text gets the label `Question without text` and stays in the request; every question id is still posed, so the server verdict is unchanged. The understanding area opens with the member's own summary (the existing outcome sentence) and one first action; `Re-check now` is a real link when it goes to the understanding step and stays a button when it opens the statement form in place.

**Files changed.** `crates/web/src/understanding_forms.rs`, `understanding.rs`, `agreement.rs`, `i18n.rs`, `i18n/en.rs`, `i18n/ko.rs`, `locale_ssr_tests.rs`; `e2e/support.ts`, the migrated specs, new `e2e/understanding-journey.spec.ts` (6 tests), `e2e/playwright.config.ts`, `e2e/README.md`.

**Review.** Quick lens, one pass: 2 findings; 1 patched (pager clamp), 1 rejected with a recorded reason. Follow-up review recommended: `false`.

**Verification (local PG and Turso compose, not hosted CI).**
- `cargo fmt --all --check`, workspace clippy, wasm clippy, `cargo xtask experience-check` (0 violations in 2596 items), `cargo xtask verify` (all guards), `cargo test -p ideapot-web --features server --lib` (1404 passed): OK after the last code edit.
- Full e2e: PG 295 passed and 1 failed (`client-relay-settings.spec.ts:342`), Turso 293 passed and 3 failed (`attention-list.spec.ts:330`, `concept-relations.spec.ts:584`, `private-panel-usability.spec.ts:419`), 4 `sharing-defaults` tests not run on each because the first project failed. The machine load average was about 30 (other projects building). Rerun alone or by file: the three Turso tests passed (3/3); the relay spec passed alone (1/1) and as the whole file (5/5) after failing twice under load while the same file passed on the unmodified tree; `sharing-defaults` passed 4/4 on PG and 4/4 on Turso.

**Residual risks.** The pager step is a local signal and restarts at the first question when the form is remounted (drafts persist). The relay-settings spec failed twice under load before passing; its failing step waits for a post-confirm relay read and is not near the changed code. Real screen-reader speech for the pager is not measured (12.32).
