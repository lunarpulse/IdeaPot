---
title: '12.30 Mobile open navigation and long purpose'
type: 'feature'
ticket: '30'
created: '2026-12-08'
status: 'built'
baseline_revision: '56b5e66a09248b2bd68c8ddbd1ae11fa2a34dd22'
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

**Problem:** Below 720px the opened navigation is a separate, height-capped row (`max-height: 60vh`) outside the scrolling content, so it can take most of a short viewport and stays fixed while the page scrolls; and the header's height with a long purpose and a space-taking (classic) scrollbar has never been measured.

**Approach:** Decision S5=A (user, 2026-12-08). Keep the navigation non-modal. Below 720px the opened navigation scrolls with the page exactly like the header (same scroll flow, no 60vh cap) and closes when a destination is chosen (already true: preserve it). The long purpose stays full and untruncated. The 200px header height stays a report-only target (contract unchanged). Measure with both overlay (non-space-taking) and classic (space-taking) scrollbars.

## Boundaries & Constraints

**Always:** Non-modal; accessible toggle state, Escape closes and focuses the toggle, destination choice closes and focuses main (settled focus), opening focuses the first nav link. The wider-panel fold layout at 720-1391px and the wide layout (nav column) are unchanged. 12.26 focus criteria (3px outline, scroll-padding, no clipping, no obscuring, ≤0.1px tolerance) hold with the nav open. Purpose text is never truncated or clamped. Measurements 320x568, 390x844, 719x900, 720x900, 1280x900; panel open/closed; nav open/closed; short and long purpose; EN and KO; overlay and classic scrollbars; both stacks.

**Never:** Make the nav modal, add a backdrop or focus trap, cap or hide header content, turn the 200px target into a failing assertion, change nav items or wording (no new text expected), touch the private panel logic. Delete previous-generation files (D32).

## I/O & Edge-Case Matrix

| Scenario | Input / State | Expected Output / Behavior | Error Handling |
|----------|--------------|---------------------------|----------------|
| Nav open below 720, short viewport | 320x568, nav open | nav, toggle, header and content scroll together as one page; content and every control reachable by scrolling and Tab; no fixed region covers focus | none |
| Choose a destination | click a nav link | nav closes, route changes without reload, main receives focus | none |
| Escape in nav | focus inside open nav | closes, toggle focused | none |
| Long purpose | purpose of several hundred characters | purpose fully visible (no clamp, no ellipsis), header grows; height is reported against 200px, never asserted | none |
| Classic scrollbar | space-taking scrollbar | measured widths/heights reported; content not clipped horizontally, no control hidden | none |
| 719/720 edge | 719 and 720 wide | 719 compact scroll-with-page, 720 existing layout | none |

</intent-contract>

## Code Map

- `style/tailwind.css` -- `.app-frame`, `.app-content`, `.workspace-nav`, `.workspace-nav--open`, `.nav-toggle` (~470-560) and the `max-width: 719.98px` blocks (~1043-1065, ~1136-1160): make the compact page scroll (nav + toggle + header + screen) in one scroller; drop the nav's 60vh cap at compact width; keep `scroll-padding`.
- `crates/web/src/app_shell.rs`, `workspace_nav.rs`, `section_scroll.rs` -- only if the DOM must change; preserve focus handoff (`focus_main_when_settled`).
- e2e: `e2e/app-shell.spec.ts` (~236-305 compact nav), `e2e/overview-decision-usability.spec.ts` (header report ~38-47,416-460; keyboard ~463-726; seeded purpose ~62-78), `e2e/support.ts` (`reportLayout`, `keyboardFocusReading`), new `e2e/compact-nav-purpose.spec.ts` (matrix), registered in `playwright.config.ts` and the root `README.md`.

## Tasks & Acceptance

**Execution:**
- [ ] `style/tailwind.css` (and DOM only if needed) -- compact page scrolls with the open nav
- [ ] e2e -- migrate `app-shell.spec.ts` compact assertions that assumed a separate nav row; new `compact-nav-purpose.spec.ts` matrix (viewports, nav, panel, purpose length, EN/KO, overlay and classic scrollbars via `ignoreDefaultArgs: ['--hide-scrollbars']`), reporting header heights via `reportLayout` and asserting reachability, focus visibility and no clipping/truncation

**Acceptance Criteria:**
- Given 320x568 with the nav open, then scrolling the page moves the nav together with the header and every nav link and the content stay reachable.
- Given a destination chosen, then the nav closes and focus is on main.
- Given a long purpose, then the full text is rendered; the header height is reported, never failed.
- Given classic and overlay scrollbars, EN and KO, both stacks, then the matrix passes and the full e2e passes.

## Implementation Notes

## Plan Change Log

- Scroll owner below 720px is `.app-frame` (not `.app-content`): the opened navigation, toggle, header and screen scroll as one page. `.app-frame` is `position: relative` there so the visually hidden text is contained and does not add to the document's own scroll range.
- 12.26 keyboard assertions that named `.app-content` as the compact scroll owner now name `.app-frame` (below 720px only); `documentScrollReading` reports `frameRange`.

## Review Triage Log

- Edge reachability only compared against the window: **patch** (nearest clipping scrollport).
- Known-limit exemption too broad (all four edges, silent skip of tall controls): **patch** (vertical edges only, only the affected controls, `tall-control` annotation, horizontal always strict).
- Obscured focus not detected: **patch** (hit test after each Tab stop; annotate only in known-limit states).
- Wide-layout scrollbar measured on `.app-content`: **patch** (`.screen`; classic mode must measure > 0 on an overflowing owner, overlay exactly 0).
- Squeezed-screen record read the focused link's scroller: **patch** (`.screen.clientHeight`).
- Measurement matrix incomplete (folded nav + panel open, 390 panel-open): **patch**.
- Full-suite evidence for both stacks: **no change** -- runs after the patches.

## Design Notes

## Verification

**Commands:**
- `cargo fmt --all --check`; workspace clippy; wasm clippy (`--features web`); `cargo test -p ideapot-web --features server --lib`; `cargo xtask experience-check`; `cargo xtask verify` -- expected: pass
- Full e2e on PG and Turso via the verify-browser runner -- expected: all pass

## Auto Run Result

**Built.** Below 720px the opened navigation, toggle, header and screen scroll as one page in `.app-frame` (no 60vh cap, non-modal; destination choice closes it, Escape closes and focuses the toggle, opening focuses the first link). From 720px up nothing changed. The long purpose is untouched (full text); the 200px header target stays report-only.

**Verification (after the last edit):**
- `cargo fmt --all --check`, workspace clippy, wasm clippy, `cargo test -p ideapot-web --features server --lib` (1417 passed), `cargo xtask experience-check` (0 violations), `cargo xtask verify` (all guards passed).
- Full e2e after the last edit: PG 312 passed; Turso 307 passed + 1 failed (`understanding-journey.spec.ts:268`, the submit request was not sent within 15 s) + 4 `sharing-defaults` not run; rerun alone on Turso: `understanding-journey` 6/6 passed, `sharing-defaults` 4/4 passed.
- New `compact-nav-purpose.spec.ts` (8 tests, overlay and classic scrollbars; classic measured > 0 on an overflowing owner, overlay exactly 0).

**Residual risks (to be decided by the user):**
- From 720px up the layout is outside S5: with the panel open the folded navigation (capped at 60vh) leaves the header toggle at the window's bottom edge, and with a ~700-character Korean purpose at 720x900 the area's screen is squeezed to ~49px because the header stays above the screen's scroll box. Content stays reachable (the spec asserts reachability and focus visibility) but the 0.1px outline-clip check is skipped there and reported as `known-limit`. A fix would extend the page-scroll layout above 720px (a design decision beyond S5).
- The 12.26 keyboard tests now name `.app-frame` as the compact scroll owner.
- Real screen-reader speech and perceived focus visibility are not measured (12.32, 14.10/13.9).

