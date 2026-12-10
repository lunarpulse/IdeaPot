---
title: '12.34 Plan record pre-check guard and the 12.24-12.26 plan records'
type: 'feature'
ticket: '34'
created: '2026-12-10'
status: done
baseline_revision: 'f34b018'
route: 'full'
route_source: 'auto'
risk: 'low'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance-retrospective.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** Retrospective finding RF-22 / action A25: plans 12.24, 12.25 and 12.26 were set to `done` with an empty `## Review Triage Log` and no `## Auto Run Result`; the 12.32 plan was bound to a ticket id (`sm-c2`) that matches no entry, so `tickets.py status` skipped it and left 12.32 `planned`. Nothing checks this before a plan is marked done.

**Approach:** (1) an xtask guard, wired into `cargo xtask verify` with a `PC:` positive control, that fails for every epic plan whose `status` is `done` when its `ticket:` is not the id of an `[[entry]]` of the same folder's `tickets.toml`, or its `## Review Triage Log` or `## Auto Run Result` has no content; plans that predate the rule are listed by file name with a reason in a single exemption list. (2) Fill the two sections of the 12.24, 12.25 and 12.26 plans from facts that exist in the repository.

## Boundaries & Constraints

**Always:** The guard reads plan frontmatter and sections without new dependencies, reports plan name and reason, passes on the real tree, and its self-test plants each violation (unbound ticket, empty triage, missing result) and a passing control and an exempt plan. The ticket binding applies to every `done` plan; the two-section rules apply to plans created on or after 2026-11-22 (the retrospective that named A13/A25) and a `done` plan without `created` is a violation. Plans that predate the guard and cannot meet it are listed in one exemption list keyed `<epic-folder>/<file>` with a reason each: the five plans created between the retrospective and the guard (12.23 and four facilitation/pilot plans) and the legacy plans with no `created`. An exemption never hides a broken ticket binding and a stale exemption fails. The list is closed: a plan written after this ticket is never added. 12.24-12.26 are repaired, not exempted. The filled sections state only what the plan's own Implementation Notes/Verification/STOP sections, the epic file Notes, `deferred-work.md`, the roadmap and the implementation commit show; where a fact has no record the section says "no record". Plan language stays that plan's language. No plan status or frontmatter changes.

**Never:** Invent review counts, test numbers or results. Edit product code or e2e. Change a plan's design or decisions. Delete previous-generation files (D32).

## Code Map

- `xtask/src/` -- new `plan_hygiene.rs` (like `registration.rs`), wired in `xtask/src/main.rs` as a real guard and a `PC:` control.
- `_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/story-private-panel-usability-plan.md` (12.24, commit `b6c3518`, range `4e8d27d..b6c3518`), `story-overview-decision-usability-plan.md` (12.25, `5f674b5`, `e2167a1..5f674b5`), `story-overview-decision-usability-2-plan.md` (12.26, `6d09c03`, `9f9691a..6d09c03`).

## Tasks & Acceptance

- [ ] `plan_hygiene.rs` guard + `PC:` control wired into `cargo xtask verify`
- [ ] 12.24, 12.25, 12.26 plans: `## Review Triage Log` and `## Auto Run Result` filled from the record

**Acceptance Criteria:**
- Given a done plan with an unbound ticket id or an empty section, then `cargo xtask verify` fails naming the plan and the reason; given the real tree, it passes with only the listed exemptions.
- Given the three repaired plans, then their two sections carry sourced facts and say "no record" where there is none.

## Implementation Notes

## Plan Change Log

## Review Triage Log

Guard (`xtask/src/plan_hygiene.rs`):
- Missing `created` switched both section rules off: **patch** (a `done` plan without `created` is a violation; legacy plans without it are named in the exemption list).
- Four exemptions postdate 12.24 against the plan text: **patch the plan text** (the list is closed and keyed by folder and file; 12.24-12.26 are repaired, not exempted).
- An exemption hid a broken ticket binding: **patch** (binding is always reported; a stale exemption fails).
- Unreadable status/frontmatter skipped the plan: **patch** (missing or unterminated frontmatter and a missing `status` are violations).
- Fenced example satisfied a missing section; annotated heading `## Review Triage Log (patch pass, ...)` rejected: **patch** (headings outside code fences, prefix match).
- `[[entry]]` with a comment, quoted `"id"` key, read error shown as unbound: **patch**.
- Cross-epic id lookup not caught by the self-test: **patch** (an id planted only in another epic must fail).
- PC marker in `main.rs` cannot detect deleting the call: **reject** -- the marker mechanism is shared by every guard; changing it is outside this ticket.

Plan records (12.24, 12.25, 12.26): about twenty wrong or unsupported statements (miscited K-items, `+275` vs 271/4, "all exit 0" while failed attempts are recorded, commits called unrecorded that are named, lens attribution, PG-only wording, the 1200x900 vs 800 viewport, the one-shot route, residual risks stated without their later disposition): **patch**, all checked against the cited sources by the coders.

## Design Notes

## Verification

- `cargo fmt --all --check`; workspace clippy; `cargo xtask verify`; `cargo xtask experience-check`.

## Auto Run Result

**Built.** `cargo xtask verify` now has `Plan record hygiene` and the control `PC: plan record hygiene rejects planted violations`. For every epic plan: a `done` plan's `ticket` must be the id of an `[[entry]]` in the same folder's `tickets.toml`; plans created on or after 2026-11-22 need non-empty `## Review Triage Log` and `## Auto Run Result`; missing or unterminated frontmatter, missing `status` and a missing `created` are violations; exemptions (11, keyed `<epic-folder>/<file>`, with reasons) cannot hide a broken binding and a stale one fails. The `## Review Triage Log` and `## Auto Run Result` of the 12.24, 12.25 and 12.26 plans are filled from the plans, the epic Notes, `deferred-work.md`, the roadmap and the implementation commits, with `기록 없음` where nothing is recorded.

**Verification (after the last edit):** `cargo fmt --all --check`; workspace clippy with `-D warnings`; `cargo xtask verify` (all guards, including both new ones). Code change is xtask only, so the web tests, e2e and wasm clippy were not rerun.

**Residual risks:** the section rules start at 2026-11-22; older plans (including 12.14's missing result, documented in the retrospective, and 12.23) stay out of the rule. The plan statements were checked by a reviewer for about 30 claims, not for every line; facts with no record (review lens model names and counts for 12.24-12.26, the full 12.25 PG run's other three non-passing tests) stay marked `기록 없음`.

