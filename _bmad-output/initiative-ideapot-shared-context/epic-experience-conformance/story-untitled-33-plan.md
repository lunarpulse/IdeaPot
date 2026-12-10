---
title: '12.33 Page scroll from 720px to 1391px'
type: 'feature'
ticket: '33'
created: '2026-12-10'
status: 'built'
baseline_revision: '1eb35b9'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: ['quick']
review_loop_iteration: 0
followup_review_recommended: false
context: ['{project-root}/CONVENTIONS.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance.md', '{project-root}/_bmad-output/initiative-ideapot-shared-context/epic-experience-conformance/epic-experience-conformance-retrospective.md']
warnings: []
deferred: []
---

<intent-contract>

## Intent

**Problem:** 12.30 (S5) made the opened navigation, toggle, header and screen scroll as one page below 720px only. From 720px up the header (and, with the private panel open, the folded navigation capped at 60vh) stays above the screen's own scroll box, so a long purpose or an opened folded navigation can leave the area's screen a few dozen pixels high (about 49px at 720x900 with a ~700-character Korean purpose). 12.30's `known-limit` states skip the outline-clipping check there (`e2e/compact-nav-purpose.spec.ts`).

**Approach:** Decision A29 (user, 2026-12-10, range "below 1392px"): extend the page-scroll layout to every width below 1392px. 1392px and wider keep the fixed header and the screen's own scroll box.

## Boundaries & Constraints

**Always:** Scroll owner by state: below 1392px with the navigation folded (below 720px, or the private panel open from 720 to 1391px) the **frame** (`.app-frame`) scrolls nav, toggle, header and screen together (as 12.30 does below 720px; the opened folded navigation has no 60vh cap); below 1392px with the navigation column shown (720 to 1391px, panel closed) the navigation column stays fixed and **`.app-content`** scrolls header and screen together; from 1392px up nothing changes (`.screen` scrolls under a fixed header). The screen is its content's height (no scroll box of its own, no size container) wherever the page scrolls. The private panel keeps its layout: beside the area from 1152px, stacked after the area below it; where it is beside the area it stays `position: sticky` and is capped to the window height (not to the former screen box: `100cqb` has no container once the screen is not one), where it is stacked it is uncapped (as 12.25/12.30 below 720px). Non-modal navigation, toggle state, Escape/destination handoffs, header wording, the 12.26 focus criteria (3px outline, scroll-padding, no clipping, not covered, 0.1px tolerance), the 200px header target (report only), the purpose in full, the signed-out frame are unchanged. The 1152 and 1392 numbers stay written out in CSS and kept equal to the tokens by the existing test.

**Never:** Change markup order, Tab order, wire/domain, wording or the >=1392px layout. Make the navigation modal. Cap or truncate the header or purpose. Loosen an existing assertion (a migrated assertion changes only the named scroll owner or the known-limit exemption). Delete previous-generation files (D32).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| 720x900, ~700 char KO purpose, panel closed | nav column | header and screen scroll together in `.app-content`; the area is reachable and focus rings unclipped | none |
| 720x900, panel open, folded nav open | frame scroller | nav, toggle, header, area and stacked panel scroll as one page; no 60vh cap | none |
| 1280x900, panel open | side-by-side panel at >=1152 | frame scrolls; panel sticky, <= window height | none |
| 1391 vs 1392 | edge | 1391 page-scroll, 1392 fixed header + `.screen` scroll | none |
| Tab walk / focus not covered | any state in range | focus visible, not clipped, not covered, owner is the scroller above | none |

</intent-contract>

## Code Map

- `style/tailwind.css` -- `.app-frame`, `.app-content`, `.screen`, `.app-main`, the `max-width: 1391.98px` blocks (`.app-frame--assistant-open` fold ~1078-1135), the 12.30 compact block (~1137-1180), `.private-facilitator` (~1449, `max-height: 100cqb`, sticky) and the stacked-panel query (~1470+).
- `crates/web/src/controls.rs` -- CSS contract tests (fold equals compact rule by rule, the 1392/1152 token test, the 12.30 compact test).
- `crates/web/src/app_shell.rs`, `workspace_nav.rs`, `section_scroll.rs` only if the DOM or focus handoff must change.
- e2e: `e2e/overview-decision-usability.spec.ts` (owner expectations at 720/1000/1280), `e2e/private-panel-usability.spec.ts` (panel cap at 1280x900, owner), `e2e/structural-evidence.spec.ts` and `e2e/structural.ts` (Tab order at 720-1391, focus cover), `e2e/compact-nav-purpose.spec.ts` (known-limit states become strict in this range; add 1000 and 1391/1392 edges), `e2e/app-shell.spec.ts`, `e2e/support.ts` (`documentScrollReading`, `keyboardFocusReading` owners), other specs grepping `.screen` as scroll owner at 720-1391.

## Tasks & Acceptance

**Execution:**
- [ ] CSS: page scroll for widths below 1392px by the owner table above; panel cap and sticky adjusted; contract tests in `controls.rs` updated
- [ ] e2e: migrate owner expectations in the range; remove the two `known-limit` exemptions in `compact-nav-purpose.spec.ts` (strict ring/clip/cover checks in range) and extend the matrix (1000, 1391, 1392)

**Acceptance Criteria:**
- Given 720x900 with a ~700-character Korean purpose, then the area is no longer squeezed and every control is reachable with unclipped, uncovered focus rings.
- Given 1391 and 1392 wide windows, then 1391 scrolls as one page and 1392 keeps the fixed header.
- Given both stacks, experience-check passes and the full e2e passes.

## Implementation Notes

## Plan Change Log

- Panel cap beside the area (1152-1391px): `100vh` (window height) instead of `100cqb` of the former screen box (452px at 1280x900), because the screen is no longer a size container below 1392px. The migrated e2e assertions bound the panel and the Ask button by the window, and the Ask button's own box stays inside it.
- Owner by state (frame / `.app-content` / `.screen`) is asserted per width in `compact-nav-purpose.spec.ts`; its `known-limit` exemptions from 12.30 are gone.

## Review Triage Log

- Classic scrollbar reserve at the 1152px edge can stack the panel (`.topic-workspace` is 1089px): **reject** -- the screen's own scrollbar already took the same 15px before this ticket; not a regression of the page-scroll change.
- Null `elementFromPoint` skipped the cover check: **patch** (shared `readFocusCover`).
- Long-Korean walk stopped at the first area control: **patch** (full Tab walk to the last expected stop).
- Ask button's own box no longer bounded by the window: **patch** (explicit top/bottom assertions).
- Panel scroll measured after the reverse pass: **patch** (forward stop, movement required when the control started outside).
- 1392px scroll only checked the header: **patch** (positive `.screen.scrollTop`, fixture that overflows at 1392x800).
- 719px Korean case dropped: **patch** (restored).
- Two-stack evidence: **no change** -- full runs follow the patches.

## Design Notes

## Verification

**Commands:**
- `cargo fmt --all --check`; workspace clippy; wasm clippy (`--features web`); `cargo test -p ideapot-web --features server --lib`; `cargo xtask experience-check`; `cargo xtask verify`
- Full e2e on PG and Turso via the verify-browser runner

## Auto Run Result

**Built.** Below 1392px the page scrolls as one: below 720px and at 720-1391px with the panel open the frame (`.app-frame`) scrolls nav, toggle, header and screen together (opened folded navigation has no 60vh cap); at 720-1391px with the panel closed `.app-content` scrolls header and screen while the navigation column stays fixed. From 1392px the header stays fixed and `.screen` scrolls as before. The `.screen` is no scroll box and no size container below 1392px; the side panel (1152-1391px) is sticky and capped at the window height, stacked below 1152px it is uncapped.

**Verification (after the last edit):**
- `cargo fmt --all --check`, workspace clippy, wasm clippy, `cargo test -p ideapot-web --features server --lib` (1460 passed), `cargo xtask experience-check` (0 violations), `cargo xtask verify` (all guards), `node e2e/check-helpers.mjs` (0 violations).
- Full e2e: PG 327 passed + 1 failed (`client-relay-settings.spec.ts:342`, known load flake), Turso 327 passed + 1 failed (`attention-list.spec.ts:330`, known flake), 4 `sharing-defaults` not run on each; rerun alone: `client-relay-settings` 5/5 (PG), `attention-list` 5/5 (Turso), `sharing-defaults` 4/4 on both.
- `compact-nav-purpose.spec.ts` (12 tests) covers 1392/1391/1280/1000/720/719 with panel closed/open, nav closed/open, short/long purpose, EN/KO, overlay and classic scrollbars, strict ring/clip/cover checks and a full Tab walk; the two 12.30 `known-limit` states no longer exist.

**Residual risks:** at >=1392px the layout is unchanged: with a very short window (1392x600) the panel's `100cqb` cap (270px) clips a 76px textarea's ring (the walk at that size failed before the test moved to 800px); it is the 12.24 design's narrow-window limit, not changed here. At 1152px with classic scrollbars the page's own scrollbar can stack the panel (the screen's scrollbar did the same before). Real screen-reader speech and perceived layout are not measured (12.32, 14.10/13.9).

