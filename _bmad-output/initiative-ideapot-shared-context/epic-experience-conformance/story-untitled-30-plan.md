---
title: '12.30 Mobile open navigation and long purpose'
type: 'feature'
ticket: '30'
created: '2026-12-08'
status: 'in-progress'
baseline_revision: 'PENDING'
route: 'full'
route_source: 'auto'
risk: 'medium'
review: 'quick'
review_source: 'pinned'
lenses_ran: []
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

## Review Triage Log

## Design Notes

## Verification

**Commands:**
- `cargo fmt --all --check`; workspace clippy; wasm clippy (`--features web`); `cargo test -p ideapot-web --features server --lib`; `cargo xtask experience-check`; `cargo xtask verify` -- expected: pass
- Full e2e on PG and Turso via the verify-browser runner -- expected: all pass
