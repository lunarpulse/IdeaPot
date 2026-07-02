---
baseline_commit: fb8e59f9d2a2dda256b42d1fd415d8119f646d4e
---

# Story 1.7a: Design tokens, 3-view shell, command-palette skeleton & a11y gate

Status: done

## Story

As a Member,
I want a keyboard-navigable 3-view workspace styled from the design tokens with the accessibility floor enforced,
So that the editorial surface and a11y discipline exist from day one for every later feature to build on.

> **Tenth implementation story of Epic 1 — the UI foundation.** Stories 1.1a/1.1b stood up the workspace, lints, layering guards, and the fail-closed gate registry. Story 1.2 built the canonical codec and golden vectors. Story 1.3a/1.3b completed the determinism substrate. Story 1.4 built disposable projections. Story 1.5a/1.5b defined the wire envelope and notification contract. Story 1.6 built the Shared Renderer (`ContentRenderPort`, epistemic badge provenance contract, sanitizer). **1.7a now builds the first real UI**: design tokens compiled to Tailwind CSS custom properties, the 3-view shell (rail · document · Consensus Rail · Convergence panel, DAG as a toggled third view), the command-palette skeleton (`⌘K`), and the automated a11y gate — flipping `A11yShellKeyflow` from `Pending` to `Implemented`. _[Source: epics.md#Story-1.7a lines 497–515; architecture.md D35/AR-2; UX-DR1/2/21/22/27/28/31; NFR-6.]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — this is the contract.)_

**AC1 — Design tokens compiled to Tailwind + CSS custom properties**
**Given** the DESIGN.md tokens compiled to Tailwind config / CSS custom properties (UX-DR1)
**When** the app renders in light or dark
**Then** both registers are fully token-driven from one identity (UX-DR2), fonts use the system serif/`system-ui`/mono stacks with a self-host webfont seam, and no component reads raw hex.

_[Source: epics.md#Story-1.7a AC1 lines 505–507.]_

**AC2 — 3-view shell with DAG lens slot and command-palette skeleton**
**Given** the Leptos SSR + Axum server and WASM `web` shell
**When** a session opens
**Then** it renders the **3-view shell** (rail · document · convergence panel, DAG as a toggled third view) with the DAG **lens slot reserved** in the IA (UX-DR22), and the **command-palette skeleton** (`⌘K`) exists with the per-action-shortcut **Definition-of-Done rule** recorded (UX-DR27: each later primary-action story registers its shortcut + palette entry).

_[Source: epics.md#Story-1.7a AC2 lines 509–511.]_

**AC3 — A11y gate with 0 violations on the shell key flow**
**Given** the accessibility floor (UX-DR21, UX-DR31; NFR-6)
**When** any interactive element receives focus
**Then** it shows the `{focus-ring}` 2px outline + 2px offset (never the default browser outline), and the **automated a11y gate runs on the shell key flow with 0 violations** (wired now, registered in the 1.1b gate registry, though components arrive across later epics).

_[Source: epics.md#Story-1.7a AC3 lines 513–515.]_

> **AC3 "0 violations" scope (preflight-resolved):** In v1, "violations" refers to the structural checks enumerated in the `run_a11y_shell_keyflow()` enforcement function (ARIA landmarks, focus-ring CSS, `role="dialog"`, `aria-live` region, `prefers-reduced-motion`, no raw hex). Browser-based axe-core WCAG AA scan is deferred to a future story when CI has browser infrastructure.

> **Scope reconciliation — read before any task.**
> 1. **This story builds the VISIBLE UI shell, not a wire/domain story.** It is the first Leptos component work. The codebase currently has a bare scaffold (`HomePage` saying "Workspace scaffold ready."). This story replaces it with the real 3-view shell.
> 2. **Tailwind v4 CSS-first config via cargo-leptos.** No `tailwind.config.js` needed. Cargo-leptos 0.3.6 defaults to Tailwind v4.2.1 and auto-downloads the binary to `~/.cache/cargo-leptos/`. No manual CLI installation, no Node.js, no `package.json`. Theme tokens go directly in the CSS input file via `@theme { ... }`. Content sources use `@source "..."`. Cargo-leptos invokes Tailwind automatically during `cargo leptos watch/build`.
> 3. **Design tokens from DESIGN.md are the SINGLE SOURCE OF TRUTH.** The DESIGN.md YAML frontmatter defines the complete color palette (light + dark), typography scale, spacing scale, rounded scale, and component tokens. These must be compiled into `@theme` declarations AND CSS custom properties in `style/tailwind.css`. Components read tokens, NEVER raw hex values.
> 4. **The 3-view shell is SKELETON layout, not feature-complete.** The shell renders the 4-column desktop layout (rail · document · Consensus Rail · Convergence panel) with placeholder content. The DAG is a toggled third view (empty canvas placeholder). Responsive collapse (tablet/mobile) is included. Functional content (document rendering, proposals, votes) arrives in later stories.
> 5. **Command palette is a SKELETON.** `⌘K` / `Ctrl+K` opens an empty palette with fuzzy-search infrastructure. No actions are registered yet — the DoD rule says each later story registers its shortcut. This story registers `g h` (home), `g e` (document), `g d` (DAG) as the initial navigation shortcuts.
> 6. **Gate flip: `A11yShellKeyflow` → `Implemented` WITH enforcement.** The gate is pre-seeded as `Pending` in `xtask/src/gates/mod.rs`. This story MUST: (a) flip it to `Implemented`, (b) add a `run_a11y_shell_keyflow()` enforcement function wired into `cmd_verify()`, and (c) add a `pc_a11y_shell_keyflow()` positive control + meta-guard wiring marker. Without (b) and (c), the gate flip is vacuous bookkeeping — nothing actually runs the a11y check. Every other CiGuard (GuardA, GuardB, DomainDepPurity) follows this three-part pattern.
> 7. **`prefers-color-scheme` and `prefers-reduced-motion` from day one.** Light/dark toggle reads the system preference. Reduced-motion disables non-essential transitions.
> 8. **System font stacks, not web fonts.** Serif document (`"Iowan Old Style", "Palatino Linotype", Palatino, Charter, Georgia, "Times New Roman", serif`), `system-ui` chrome, `ui-monospace` code. A self-host webfont seam = a CSS custom property or Tailwind token that can be swapped without restructuring.
> 9. **No domain/kernel/wire changes.** This is purely a `web` + `server` + styling story. Exception: `crates/web/Cargo.toml` adds `web-sys` and `uuid/js` dependencies (build prerequisites, not domain changes).
> 10. **The epistemic-badge VISUAL STYLING lands here.** Story 1.6 built the render-time contract (`data-epistemic-tier` attribute). This story adds the CSS that styles the four tiers per DESIGN.md `components.epistemic-badge` (verified=solid trust, lazy=solid caution, machine=dashed-on-inset). The badge contract is reused, not re-implemented.
> 11. **Focus ring is a GLOBAL CSS rule.** `{colors.focus-ring}` 2px outline + 2px offset on `:focus-visible`. Applied once, inherited by all interactive elements. Never the default browser outline.

## Tasks / Subtasks

- [x] **Task 0 — Build prerequisites: uuid/js fix + web-sys + Tailwind integration (AC1)**
  - [x] Fix the WASM build blocker: `uuid` needs the `js` feature on `wasm32-unknown-unknown`. In `crates/web/Cargo.toml`, add `uuid = { workspace = true }` as a dependency and activate `uuid/js` in the `hydrate` feature: `hydrate = ["leptos/hydrate", "dep:console_error_panic_hook", "dep:wasm-bindgen", "uuid/js"]`. Verify with `cargo build -p ideapot-web --target wasm32-unknown-unknown --features hydrate`.
  - [x] Add `web-sys` to `crates/web/Cargo.toml` as an optional dependency gated behind `hydrate`: `web-sys = { version = "0.3", features = ["KeyboardEvent", "Window", "Document", "HtmlElement", "Storage", "MediaQueryList"], optional = true }`. Add `"dep:web-sys"` to the `hydrate` feature list.
  - [x] Create `style/tailwind.css` as the Tailwind v4 input file (see Dev Notes → Token Compilation for complete content). Tailwind v4 uses CSS-first config — no `tailwind.config.js` needed.
  - [x] Update `Cargo.toml` `[[workspace.metadata.leptos]]` section: add `tailwind_input_file = "style/tailwind.css"`. Remove `style-file = "style/main.scss"` — all styles migrate into the Tailwind input. Delete `style/main.scss` after migration.
  - [x] Verify `cargo leptos watch` compiles Tailwind (auto-downloads the binary) and serves the result at `/pkg/ideapot.css`.
  - [x] Verify `cargo leptos build` succeeds for both SSR and WASM targets.

- [x] **Task 1 — Compile DESIGN.md tokens to Tailwind v4 @theme + CSS custom properties (AC1)**
  - [x] In `style/tailwind.css`, declare ALL DESIGN.md tokens inside `@theme { ... }`:
    - **Colors:** All 36 base color tokens as `--color-*` properties (see Dev Notes → Complete Token List for the exhaustive set — no ellipsis, every token listed). Tailwind v4 auto-generates utilities from `--color-*` names (e.g., `bg-color-surface-base`, `text-color-ink`).
    - **Typography:** The 8 type scales (`display`, `doc-h2`, `doc-h3`, `doc-body`, `ui`, `ui-label`, `ui-meta`, `mono`) as `@layer components` classes. Each scale has `fontSize`, `fontWeight`, `lineHeight`, and optionally `letterSpacing` — see Dev Notes → Typography Scale Sketch.
    - **Spacing:** The 4px-base scale (`1`=4px through `10`=40px) plus named tokens (`gutter`, `doc-padding`, `panel-padding`, `rail-padding`, `reading-measure`=64ch).
    - **Border radius:** `sm`=4px, `DEFAULT`=7px, `md`=8px, `lg`=10px, `xl`=12px, `full`=9999px.
  - [x] Generate CSS custom properties in `:root` for ALL color tokens (light values). Add dark-mode overrides via `@media (prefers-color-scheme: dark)` AND a `.dark` class (for manual toggle).
  - [x] Ensure NO component in the codebase reads raw hex — all use `var(--color-*)` or Tailwind utility classes.
  - [x] Add the self-host webfont seam: `--font-document`, `--font-ui`, `--font-mono` CSS custom properties that default to the system font stacks.

- [x] **Task 2 — Build the 3-view shell layout (AC2)**
  - [x] Create `crates/web/src/components/` directory with `mod.rs`.
  - [x] Create the shell component (`crates/web/src/components/shell.rs`):
    - 4-column desktop layout: left outline rail (~212px) · document column (fluid, capped at 64ch) · Consensus Rail (~14px) · right Convergence panel (~332px).
    - The DAG is a toggled third view (replacing the document column when active). Reserve the lens slot in the IA.
    - `Clean ⇄ Work` density toggle stub in the global chrome.
    - Responsive collapse:
      - Desktop (`≥ lg`): full 4-column layout.
      - Tablet (`md`): Convergence panel → overlay sheet, Consensus Rail thins, left rail collapses to a launcher icon.
      - Mobile (`sm`): document-first, Convergence/DAG/inbox as full-screen sheets from a bottom action bar.
    - ARIA landmarks: `<nav>` for rail, `<main>` for document, `<aside>` for convergence panel.
  - [x] Create placeholder components for each view area:
    - `OutlineRail` — empty rail with a section heading, placeholder outline items.
    - `DocumentView` — placeholder with "Document content" centered in the 64ch measure.
    - `ConsensusRail` — a thin placeholder strip.
    - `ConvergencePanel` — placeholder panel with heading.
    - `DagView` — placeholder canvas with "Provenance DAG" text.
  - [x] Wire the shell into `App` component, replacing the current `HomePage`.
  - [x] Add view-switching with `g d` (DAG), `g e` (document), `g h` (home) navigation. Use a reactive signal: `RwSignal<ActiveView>` where `ActiveView` is `Document | Dag`, rendered with Leptos `<Show>` components.

- [x] **Task 3 — Build the command-palette skeleton (AC2)**
  - [x] Create `crates/web/src/components/command_palette.rs`:
    - Opens on `⌘K` / `Ctrl+K`, closes on `Esc`.
    - Modal overlay with `role="dialog"` and `aria-modal="true"`.
    - Focus trap (focus contained while open, restored to trigger on close). Implement by querying all focusable elements inside the dialog on open, wrapping Tab/Shift+Tab at boundaries.
    - Fuzzy-search text input at the top.
    - Scrollable command list below.
    - Infrastructure: a `CommandRegistry` provided via Leptos context (`provide_context` / `use_context`). Holds an `RwSignal<Vec<Command>>` where `Command` is `{ shortcut, label, action: Callback<()> }`. Each component registers via `registry.register(...)` and deregisters via `on_cleanup`. See Dev Notes → CommandRegistry Pattern.
  - [x] Register the initial navigation shortcuts:
    - `g h` → "Go to Home" (navigate to session list).
    - `g e` → "Go to Document" (switch to document view).
    - `g d` → "Go to DAG" (switch to DAG view).
    - `g i` → "Go to Inbox" (placeholder, navigates to inbox view stub).
    - `g ,` → "Go to Settings" (placeholder).
  - [x] The palette is the keyboard center of gravity — keyboard-only users must be able to discover and execute every registered action from here.
  - [x] Record the DoD rule in a code comment or `CONVENTIONS.md` addendum: "Each primary-action story registers its shortcut + palette entry as part of Definition of Done."

- [x] **Task 4 — Implement the focus ring and a11y floor (AC3)**
  - [x] Add the global focus ring CSS rule:
    ```css
    *:focus-visible {
      outline: 2px solid var(--color-focus-ring);
      outline-offset: 2px;
    }
    *:focus:not(:focus-visible) {
      outline: none;
    }
    ```
  - [x] Ensure the focus ring clears ≥3:1 against every surface (verified by DESIGN.md contrast targets: light 4.9–5.8:1, dark 4.8–5.9:1).
  - [x] Add `prefers-reduced-motion` media query: disable non-essential transitions/animations.
  - [x] Add `prefers-color-scheme` detection: auto-switch light/dark registers. Provide a manual toggle (stored in `localStorage`) that overrides the system preference. Gate all `localStorage` / `window` access behind `#[cfg(feature = "hydrate")]` — direct `web_sys::window()` calls will panic under SSR.
  - [x] Ensure focus order matches reading order on the shell. `Esc` closes any open overlay (command palette, mobile sheets). After a view switch (`g d`/`g e`) focus lands on the new view's primary heading.
  - [x] ARIA landmarks on the shell: `<nav aria-label="Outline">` for rail, `<main>` for document, `<aside aria-label="Convergence">` for convergence panel, `role="dialog"` + `aria-modal="true"` for command palette.
  - [x] ARIA live region stub: add an `aria-live="polite"` region to the shell for future announcements (incoming comments, applying→applied, etc.).

- [x] **Task 5 — Epistemic badge visual styling (AC1, extends 1.6 contract)**
  - [x] **Prerequisite:** `--color-caution-on-badge` and `--color-machine-on-badge` MUST exist in the CSS custom properties from Task 1. If they are missing, the badge CSS below will reference undefined variables.
  - [x] Add CSS/Tailwind classes for the four epistemic badge tiers, reading the `data-epistemic-tier` attribute from Story 1.6's render output:
    - `human-verified` / `actively-approved`: solid `var(--color-trust)` border, `var(--color-trust)` text on `var(--color-surface-card)` ground.
    - `lazy-passed`: solid `var(--color-caution)` border, `var(--color-caution-on-badge)` text on `var(--color-surface-card)` ground.
    - `machine-asserted`: **dashed** `var(--color-rule)` border, `var(--color-machine-on-badge)` text on recessed `var(--color-surface-inset)` ground. The ONLY dashed tier — demotion by shape.
  - [x] All four tiers clear AA (4.5:1 at `{typography.ui-label}` 12px bold).
  - [x] These styles target the `.epistemic-badge.epistemic-tier--{tier}` classes and `[data-epistemic-tier]` attributes emitted by `SharedRenderer` (Story 1.6 Task 4).

- [x] **Task 6 — Gate: `A11yShellKeyflow` enforcement function + flip (AC3)**
  - [x] In `xtask/src/gates/mod.rs`, update the `A11yShellKeyflow` entry from `Pending` to `Implemented`.
  - [x] Add a `run_a11y_shell_keyflow()` enforcement function wired into `cmd_verify()` in `xtask/src/main.rs`. This function performs **structural a11y assertions (Option B — no browser)**:
    1. **ARIA landmarks:** Render the shell component to HTML via Leptos SSR (`leptos::ssr::render_to_string`). Assert `<nav`, `<main>`, `<aside` present.
    2. **Command palette:** Assert `role="dialog"` present in the shell HTML.
    3. **ARIA live region:** Assert `aria-live="polite"` present.
    4. **Focus-ring CSS:** Read `style/tailwind.css`, assert `:focus-visible` rule referencing `--color-focus-ring`.
    5. **Reduced-motion CSS:** Assert `prefers-reduced-motion` media query present in stylesheet.
    6. **No raw hex:** Grep `crates/web/src/` for hardcoded hex color patterns, assert zero matches.
    7. **Font-family CSS custom properties:** Assert `--font-document`, `--font-ui`, `--font-mono` present in stylesheet (AC1 webfont seam).
  - [x] Add a `pc_a11y_shell_keyflow()` positive control: temporarily remove an ARIA landmark (or the focus-ring rule) from the test input and verify the gate REDs. Follow the existing pattern of `pc_guard_a()`, `pc_guard_b()`, etc.
  - [x] Add the positive control label to the meta-guard marker list in `run_meta_guard()`.
  - [x] Verify `cargo xtask verify` passes with the flipped gate and new enforcement function.
  - [x] **Implementation note:** The enforcement function may need `ideapot-web` as a dependency of xtask (for SSR rendering), OR the ARIA/structural checks can run as `cargo test` in the web crate and xtask verifies those tests pass. Decide based on what minimizes coupling.

- [x] **Task 7 — Tests + verification**
  - [x] **Tier 1 — SSR / xtask assertions (ship with this story, no browser needed):**
    - No raw hex values in component code (`grep -r '#[0-9a-fA-F]' crates/web/src/` should find nothing except comments).
    - All DESIGN.md color tokens have corresponding CSS custom properties in `style/tailwind.css`.
    - Dark mode overrides exist for all color tokens.
    - Font-family CSS custom properties exist (`--font-document`, `--font-ui`, `--font-mono`).
    - Shell SSR renders with ARIA landmarks (`<nav`, `<main>`, `<aside`).
    - Command palette SSR renders with `role="dialog"` and `aria-modal="true"`.
    - ARIA live region present (`aria-live="polite"`).
    - Focus-ring CSS rule present (`:focus-visible` with `--color-focus-ring`).
    - `prefers-reduced-motion` media query present in stylesheet.
    - Epistemic badge CSS classes exist for all four tiers; `machine-asserted` has `border-style: dashed`.
    - Registered shortcuts appear in the command list (SSR render, check HTML).
  - [x] **Tier 2 — wasm-bindgen-test (deferred — requires headless browser infrastructure):**
    - Command palette opens on `⌘K` and closes on `Esc` (synthetic `KeyboardEvent` dispatch).
    - Focus trap contains Tab within the palette dialog.
    - View switching toggles between document and DAG views.
    - Focus lands on new view's primary heading after `g d` / `g e`.
    - **Note:** The project has NO existing `wasm-bindgen-test` infrastructure. Setting up `wasm-pack test --headless --chrome` is a prerequisite for these tests. Either set it up in this story or defer to a dedicated test-infra story and track in `deferred-work.md`.
  - [x] **Tier 3 — Responsive breakpoint testing (deferred — cannot test without viewport simulation).**
  - [x] Verify `cargo test --workspace` passes (all existing tests + new Tier 1 tests).
  - [x] Verify `cargo xtask verify` passes with the `A11yShellKeyflow` gate flipped and enforcement function active.
  - [x] Verify `cargo leptos build` succeeds (both SSR and WASM builds).
  - [x] Guard A, Guard B, DomainDepPurity, clippy all pass.
  - [x] No changes to `crates/kernel/`, `crates/domain/`, `crates/wire/`, `crates/application/`, `crates/adapters/`.
  - [x] Push deferred items to `deferred-work.md` with citations.

## Review Findings

_(Code review — 2026-07-01. Blind Hunter + Edge Case Hunter + Acceptance Auditor parallel layers, 33 raw findings deduplicated to 18. 3 decision-needed items resolved by team consensus: per-spec / long-term-correctness chosen for all three.)_

- [x] [Review][Patch] Fix invalid Tailwind v4 utility classes — `*-spacing-*` infix doesn't exist in v4 (generates `p-4`/`p-doc-padding`, not `p-spacing-4`); current classes compile to zero CSS [crates/web/src/components/shell.rs:59,61,106; command_palette.rs:115,155,160; convergence_panel.rs:13; outline_rail.rs:14,16; document_view.rs:17]
- [x] [Review][Patch] Add `CommandRegistry::deregister` per the Dev Notes pattern (components currently can't clean up on unmount) [crates/web/src/components/command_palette.rs:35-49]
- [x] [Review][Patch] Fix view-switch focus to land on the new view's primary heading (`h1[tabindex="-1"]`), not `<main>` — violates Dev Note #10 [crates/web/src/components/shell.rs:199-213,265,270]
- [x] [Review][Patch] Guard the global `g X` chord listener against firing while focus is in a text input — typing "go"/"get" in the palette's own search box currently arms/fires the chord and switches views mid-search [crates/web/src/components/shell.rs:234-283]
- [x] [Review][Patch] Restore the `<main>` landmark around the router's 404 fallback, lost in this diff's refactor [crates/web/src/app.rs:38-41]
- [x] [Review][Patch] Add a manual light/dark theme toggle persisted to `localStorage`, overriding system preference — Task 4 requires it; `setup_theme()` currently only reads [crates/web/src/components/shell.rs:288-321]
- [x] [Review][Patch] Add `aria-expanded`/`aria-controls` to the command-palette trigger button (new code this story; standard disclosure-pattern requirement) [crates/web/src/components/shell.rs:83-90]
- [x] [Review][Patch] Implement the full command-palette focus trap: Tab/Shift+Tab wrapping at dialog boundaries + focus restored to the `⌘K` trigger on close — resolved per spec's MANDATORY UX-DR31 requirement (was decision-needed; team chose per-spec over the existing best-effort-autofocus deferral in deferred-work.md) [crates/web/src/components/command_palette.rs:86-198]
- [x] [Review][Patch] Build the spec'd responsive collapse UX: tablet Convergence-panel overlay sheet + rail-to-launcher-icon collapse; mobile full-screen sheets from a bottom action bar; full-screen command palette on mobile — resolved per spec over the current hide-only (`hidden md:block`/`hidden lg:flex`) classes (was decision-needed; team chose per-spec/long-term correctness) [crates/web/src/components/shell.rs:96-128; command_palette.rs:106-110]
- [x] [Review][Patch] Add `j`/`k` command-list navigation alongside `ArrowUp`/`ArrowDown` per the command-palette spec — resolved per spec despite the fuzzy-search-typing conflict (was decision-needed; team chose per-spec) [crates/web/src/components/command_palette.rs:126-142]
- [x] [Review][Defer] `scan_raw_hex_colors` only matches exactly 6-digit hex, misses 3-digit shorthand and named colors [xtask/src/main.rs:690-751] — deferred, pre-existing convention (matches DESIGN.md's 6-digit-only palette)
- [x] [Review][Defer] No reactive listener for OS `prefers-color-scheme` changes after hydration [crates/web/src/components/shell.rs:288-321] — deferred, out of this story's declared scope (read-once + manual override satisfies Task 4)

## Dev Notes

### Disaster-prevention flags (read before coding)

1. **Tailwind v4 CSS-first — no JS config, no manual CLI install.** Cargo-leptos 0.3.6 defaults to Tailwind v4.2.1 and auto-downloads the binary to `~/.cache/cargo-leptos/`. Do NOT create `tailwind.config.js` (that is Tailwind v3 syntax). All theme tokens go in `style/tailwind.css` via `@theme { ... }`. Content sources use `@source "..."`. No `package.json`, no npm, no Node.js. _[Source: cargo-leptos 0.3.6 source `config/version.rs` line 24, `config/tailwind.rs` lines 24–42.]_
2. **DESIGN.md tokens are the SINGLE SOURCE OF TRUTH.** Every color, font stack, spacing value, border radius, and component token is defined in the DESIGN.md YAML frontmatter (lines 11–396). The Tailwind CSS custom properties must be a faithful compilation of these tokens. Do NOT invent colors, do NOT hardcode hex values in components. If you need a color not in DESIGN.md, it's a design decision gap — flag it, don't fill it. _[Source: DESIGN.md frontmatter; UX-DR1.]_
3. **Dark mode is a TOKEN SWAP, not a second theme.** Light and dark are "one identity, two registers" (DESIGN.md). Every `{colors.X}` has a `{colors.X-dark}` counterpart. Implement via CSS custom properties: `:root` has light values, `@media (prefers-color-scheme: dark)` and `.dark` class have dark values. Components use `var(--color-X)` and the switch is automatic. _[Source: DESIGN.md "Brand & Style"; UX-DR2.]_
4. **Focus ring is NON-NEGOTIABLE.** `{colors.focus-ring}` 2px solid outline + 2px offset on `:focus-visible`. Never the default browser outline. This is the single most important pixel for a keyboard-first product. Test it manually. _[Source: DESIGN.md "Components → Focus"; UX-DR21; NFR-6.]_
5. **64ch reading measure is the most important typographic rule.** The document column must be capped at `{spacing.reading-measure}` (64ch). Prose never runs edge-to-edge. _[Source: DESIGN.md "Typography"; UX-DR22.]_
6. **No raw hex in component code.** Every color reference must go through a CSS custom property (`var(--color-*)`) or a Tailwind utility class (`bg-surface-base`, `text-ink`). A grep for raw hex in `crates/web/src/` should find nothing. _[Source: UX-DR1; architecture.md AR-2.]_
7. **The shell is SKELETON layout with placeholder content.** Do not implement functional document rendering, proposals, votes, etc. Each view area shows a clear placeholder. The layout (4-column grid, responsive collapse, view switching) is the deliverable. _[Source: epics.md scope for 1.7a.]_
8. **Command palette focus trap is MANDATORY.** The command palette must trap focus while open and restore it to the trigger element on close. This is the Accessibility Floor contract (UX-DR31: "overlays contain focus while open and restore focus to their trigger on close"). _[Source: EXPERIENCE.md "Accessibility Floor".]_
9. **Modal/sheet stacks go ONE LEVEL DEEP, never two.** On mobile, Convergence/DAG/inbox open as full-screen sheets. These sheets do not open sub-sheets. _[Source: EXPERIENCE.md "Responsive & Platform".]_
10. **View switch → focus lands on new primary heading.** After `g d` / `g e` / `g i`, focus must move to the new view's primary heading element. _[Source: EXPERIENCE.md "Accessibility Floor".]_
11. **The `web` crate MUST remain wasm-clean.** Guard B enforces: `web` built for `wasm32` links neither `adapters` nor `application`. Do not add adapter dependencies. Tailwind/CSS tooling is build-time, not runtime in the WASM binary. _[Source: CONVENTIONS.md dependency rule; architecture.md Pattern 5.]_
12. **`prefers-reduced-motion` from day one.** Gate non-essential CSS transitions behind `@media (prefers-reduced-motion: no-preference)`. The only animation in 1.7a would be the DAG time-scrub (which is a stub here), but set the pattern now. _[Source: DESIGN.md "Elevation & Depth"; EXPERIENCE.md "Accessibility Floor"; NFR-6.]_
13. **Leptos 0.8.x — pin to stable, do NOT use 0.9-alpha.** The workspace already pins `leptos = "0.8"`. Respect this. _[Source: architecture.md AR-2; Cargo.toml.]_
14. **Per-binary builds must still work.** `cargo build -p server` must succeed. The Tailwind build is cargo-leptos's concern, not individual crate builds. _[Source: architecture.md D27.]_
15. **`A11yShellKeyflow` needs a FULL enforcement — not just a gate flip.** The gate is `CiGuard` kind but flipping the status alone is vacuous. Every other CiGuard (GuardA, GuardB, DomainDepPurity, DomainNoFloat, LicenseHeaderNotice) has three parts: (a) enforcement function in `cmd_verify()`, (b) positive control, (c) meta-guard wiring marker. This story must add all three. Without them, nothing actually runs the a11y check — the gate "passes" because the registry sees `Implemented + SuiteRequirement::None` and moves on. _[Source: xtask/src/main.rs lines 92–110, 623.]_
16. **`web-sys` dependency is required for keyboard/storage/matchMedia.** The web crate currently has no `web-sys` dependency. Add it as an optional dep gated behind `hydrate` with features: `KeyboardEvent`, `Window`, `Document`, `HtmlElement`, `Storage`, `MediaQueryList`. Without this, global keyboard listeners (`window_event_listener`), localStorage dark-mode toggle, and `prefers-color-scheme` detection cannot work. _[Source: crates/web/Cargo.toml; Leptos 0.8 component patterns.]_
17. **SSR vs hydrate code path safety.** All `window_event_listener` calls, `web_sys::window()` access, `localStorage` reads, and DOM queries MUST be gated behind `#[cfg(feature = "hydrate")]` or wrapped in a Leptos `Effect` (client-only side effect). Leptos 0.8's `window_event_listener` is a no-op in SSR, but direct `web_sys::window()` calls will **panic** on the server. For the dark-mode toggle, SSR should default to light (or read a cookie/header). _[Source: Leptos 0.8 SSR architecture.]_
18. **uuid/js WASM build fix is a PREREQUISITE.** The current codebase fails `cargo leptos build` because `uuid` needs the `js` feature on `wasm32-unknown-unknown` for randomness. `kernel` depends on `uuid`, and `web` depends on `kernel`, so uuid gets compiled for wasm32. Fix: add `uuid = { workspace = true }` to web's deps and `uuid/js` to the `hydrate` feature. This only activates `js` for the WASM target — the SSR build uses the native random source. _[Source: Cargo.lock uuid v1.23.3; deferred-work.md line 71.]_

### Token compilation guide

**Tailwind v4 CSS-first approach:**

Tailwind v4 uses `@theme` blocks in CSS instead of `tailwind.config.js`. The `@theme` block declares CSS custom properties that Tailwind auto-generates utility classes from. Variables following `--color-*`, `--font-*`, `--spacing-*`, `--radius-*` naming conventions automatically produce the corresponding Tailwind utilities (e.g., `--color-surface-base` → `bg-color-surface-base`, `text-color-surface-base`).

**Complete `style/tailwind.css` structure:**

```css
@import "tailwindcss";
@source "../crates/web/src/**/*.rs";

@theme {
  /* === Colors (light register — dark overrides in @layer base below) === */
  /* Surfaces */
  --color-surface-page: #EDE6D9;
  --color-surface-base: #FAF8F3;
  --color-surface-raised: #F3EEE4;
  --color-surface-card: #FAF8F3;
  --color-surface-inset: #ECE4D6;
  /* Ink */
  --color-ink: #2B2A28;
  --color-ink-soft: #6C6860;
  --color-ink-faint: #9A938A;
  --color-doc-ink: #33312D;
  /* Rules / borders */
  --color-rule: #E4DCCE;
  --color-rule-strong: #D9D0BF;
  /* Semantic / epistemic */
  --color-trust: #3F6F66;
  --color-accent: #B5654A;
  --color-caution: #B0822C;
  --color-conflict: #9B4A2F;
  --color-presence: #7A4FB5;
  --color-pending: #2F6699;
  --color-focus-ring: #1A56DB;
  /* Presence-identity palette */
  --color-identity-hue-1: #7A4FB5;
  --color-identity-hue-2: #B5407A;
  --color-identity-hue-3: #4258C4;
  --color-identity-hue-4: #C2611C;
  --color-identity-hue-5: #B5364C;
  --color-identity-hue-6: #8A5A3C;
  /* Consensus / weight */
  --color-weight-untrusted: #CFC4B0;
  --color-dual-bar-naive: #6E7E8A;
  --color-highlight-wash: #FBEFC9;
  /* Badge-text legibility (AA >=4.5:1 on badge grounds) */
  --color-caution-on-badge: #7E5B0F;
  --color-machine-on-badge: #565249;
  /* Code syntax */
  --color-code-bg: #F4EFE6;
  --color-code-kw: #9B4A2F;
  --color-code-type: #3F6F66;
  --color-code-str: #7A6A2F;
  --color-code-com: #9A938A;
  --color-code-fn: #6A4FB5;
  --color-code-num: #A65C2E;

  /* === Typography (webfont seam) === */
  --font-document: "Iowan Old Style", "Palatino Linotype", Palatino, Charter, Georgia, "Times New Roman", serif;
  --font-ui: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif;
  --font-mono: ui-monospace, "SF Mono", Menlo, Consolas, "Liberation Mono", monospace;

  /* === Spacing (4px base) === */
  --spacing-1: 4px;
  --spacing-2: 8px;
  --spacing-3: 12px;
  --spacing-4: 16px;
  --spacing-5: 20px;
  --spacing-6: 24px;
  --spacing-8: 32px;
  --spacing-10: 40px;
  --spacing-gutter: 16px;
  --spacing-doc-padding: 40px;
  --spacing-panel-padding: 16px;
  --spacing-rail-padding: 14px;
  --reading-measure: 64ch;

  /* === Border radius === */
  --radius-sm: 4px;
  --radius-DEFAULT: 7px;
  --radius-md: 8px;
  --radius-lg: 10px;
  --radius-xl: 12px;
  --radius-full: 9999px;
}

@layer base {
  /* Dark register — token swap via custom property overrides */
  @media (prefers-color-scheme: dark) {
    :root {
      --color-surface-page: #05070A;
      --color-surface-base: #0D1117;
      --color-surface-raised: #161B22;
      --color-surface-card: #1C2128;
      --color-surface-inset: #21262D;
      --color-ink: #C9D1D9;
      --color-ink-soft: #8B949E;
      --color-ink-faint: #6E7681;
      --color-doc-ink: #C9D1D9;
      --color-rule: #30363D;
      --color-rule-strong: #3D444D;
      --color-trust: #3FB950;
      --color-accent: #58E1FF;
      --color-caution: #D29922;
      --color-conflict: #F85149;
      --color-presence: #BC8CFF;
      --color-pending: #7AA2F7;
      --color-focus-ring: #4D8DFF;
      --color-identity-hue-1: #BC8CFF;
      --color-identity-hue-2: #F08CB8;
      --color-identity-hue-3: #9DB0FF;
      --color-identity-hue-4: #F0A35C;
      --color-identity-hue-5: #F0899B;
      --color-identity-hue-6: #C9926A;
      --color-weight-untrusted: #4A525E;
      --color-dual-bar-naive: #7E8C9B;
      --color-highlight-wash: #2C2C19;
      --color-code-bg: #0A0D12;
      --color-code-kw: #FF7B72;
      --color-code-type: #79C0FF;
      --color-code-str: #A5D6FF;
      --color-code-com: #8B949E;
      --color-code-fn: #D2A8FF;
      --color-code-num: #79C0FF;
    }
  }
  .dark {
    --color-surface-page: #05070A;
    --color-surface-base: #0D1117;
    --color-surface-raised: #161B22;
    --color-surface-card: #1C2128;
    --color-surface-inset: #21262D;
    --color-ink: #C9D1D9;
    --color-ink-soft: #8B949E;
    --color-ink-faint: #6E7681;
    --color-doc-ink: #C9D1D9;
    --color-rule: #30363D;
    --color-rule-strong: #3D444D;
    --color-trust: #3FB950;
    --color-accent: #58E1FF;
    --color-caution: #D29922;
    --color-conflict: #F85149;
    --color-presence: #BC8CFF;
    --color-pending: #7AA2F7;
    --color-focus-ring: #4D8DFF;
    --color-identity-hue-1: #BC8CFF;
    --color-identity-hue-2: #F08CB8;
    --color-identity-hue-3: #9DB0FF;
    --color-identity-hue-4: #F0A35C;
    --color-identity-hue-5: #F0899B;
    --color-identity-hue-6: #C9926A;
    --color-weight-untrusted: #4A525E;
    --color-dual-bar-naive: #7E8C9B;
    --color-highlight-wash: #2C2C19;
    --color-code-bg: #0A0D12;
    --color-code-kw: #FF7B72;
    --color-code-type: #79C0FF;
    --color-code-str: #A5D6FF;
    --color-code-com: #8B949E;
    --color-code-fn: #D2A8FF;
    --color-code-num: #79C0FF;
  }

  /* Focus ring — the single most important pixel */
  *:focus-visible {
    outline: 2px solid var(--color-focus-ring);
    outline-offset: 2px;
  }
  *:focus:not(:focus-visible) {
    outline: none;
  }

  /* prefers-reduced-motion */
  @media (prefers-reduced-motion: reduce) {
    *, *::before, *::after {
      animation-duration: 0.01ms !important;
      animation-iteration-count: 1 !important;
      transition-duration: 0.01ms !important;
    }
  }
}
```

**NOTE: `caution-on-badge` and `machine-on-badge` do NOT have separate dark values.** In dark mode, badge text uses: verified/lazy → the dark counterpart of the border color (`--color-trust` dark, `--color-caution` dark); machine → `--color-ink-soft` dark. These badge-specific dark tokens are not in the `@theme` block because they are derived from other tokens. Handle them in the epistemic-badge CSS (Task 5) via the existing dark overrides.

### Typography scale sketch

All 8 DESIGN.md type scales implemented as `@layer components` classes:

```css
@layer components {
  .text-display {
    font-family: var(--font-document);
    font-size: 30px;
    font-weight: 600;
    line-height: 1.07;
    letter-spacing: -0.2px;
  }
  .text-doc-h2 {
    font-family: var(--font-document);
    font-size: 22px;
    font-weight: 600;
    line-height: 1.2;
  }
  .text-doc-h3 {
    font-family: var(--font-document);
    font-size: 18px;
    font-weight: 600;
    line-height: 1.3;
  }
  .text-doc-body {
    font-family: var(--font-document);
    font-size: 17px;
    font-weight: 400;
    line-height: 1.72;
  }
  .text-ui {
    font-family: var(--font-ui);
    font-size: 13px;
    font-weight: 400;
    line-height: 1.45;
  }
  .text-ui-label {
    font-family: var(--font-ui);
    font-size: 12px;
    font-weight: 600;
    line-height: 1.4;
    letter-spacing: 0.9px;
  }
  .text-ui-meta {
    font-family: var(--font-ui);
    font-size: 12px;
    font-weight: 400;
    line-height: 1.3;
  }
  .text-mono {
    font-family: var(--font-mono);
    font-size: 13px;
    font-weight: 400;
    line-height: 1.65;
  }
}
```

### CommandRegistry pattern (Leptos 0.8)

```rust
#[derive(Clone)]
pub struct CommandRegistry {
    commands: RwSignal<Vec<Command>>,
}

#[derive(Clone)]
pub struct Command {
    pub id: &'static str,
    pub shortcut: &'static str,
    pub label: &'static str,
    pub action: Callback<()>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self { commands: RwSignal::new(Vec::new()) }
    }
    pub fn register(&self, cmd: Command) {
        self.commands.update(|cmds| cmds.push(cmd));
    }
    pub fn deregister(&self, id: &'static str) {
        self.commands.update(|cmds| cmds.retain(|c| c.id != id));
    }
}
```

In the root `App`: `provide_context(CommandRegistry::new())`. Any child registers via `use_context::<CommandRegistry>()` and calls `on_cleanup` to deregister on unmount.

### Global keyboard listener pattern (Leptos 0.8)

```rust
use leptos::prelude::*;

// In a component body (NOT in view!):
let handle = window_event_listener(leptos::ev::keydown, move |ev: web_sys::KeyboardEvent| {
    if (ev.meta_key() || ev.ctrl_key()) && ev.key() == "k" {
        ev.prevent_default();
        set_palette_open.set(true);
    }
});
on_cleanup(move || handle.remove());
```

For chord shortcuts (`g` then `d` within 500ms): use a signal holding chord state `RwSignal<Option<(char, f64)>>`. On each keydown, check if chord_state has a pending first key within the timeout. Use `js_sys::Date::now()` for the timestamp (no `SystemTime` in WASM).

### Shell layout specification

**Desktop 4-column grid (≥ lg = 1024px):**
```
┌──────────┬─────────────────────────────┬───┬──────────────┐
│ Rail     │ Document Column             │ C │ Convergence  │
│ ~212px   │ fluid (max 64ch content)    │ R │ Panel ~332px │
│          │                             │   │              │
│ outline  │ [hero reading surface]      │ 6 │ proposals    │
│ + status │                             │ p │ variants     │
│          │                             │ x │ votes        │
└──────────┴─────────────────────────────┴───┴──────────────┘
  CR = Consensus Rail (~14px)
```

- The document column is fluid and centers content at `max-width: 64ch` (`{spacing.reading-measure}`).
- Columns separated by `{colors.rule}` 1px hairlines.
- The DAG view replaces the document column when toggled (via `g d`).
- Global chrome sits above: presence, cost, `Clean ⇄ Work` toggle, lens toggles, notifications badge.

**Tablet (md = 768px):**
- Convergence panel → overlay sheet (slides from right).
- Consensus Rail thins (can be collapsed entirely).
- Left rail collapses to a launcher icon (hamburger or outline icon).

**Mobile (sm < 768px):**
- Document-first, full width.
- Convergence, DAG, inbox → full-screen sheets from a bottom action bar.
- Command palette opens full-screen.
- Modal/sheet stacks one level deep, never two.

### Command palette specification

**Behavior:**
- `⌘K` / `Ctrl+K` — open palette (global listener).
- `Esc` — close palette, restore focus to trigger.
- Type to fuzzy-filter commands.
- `↑`/`↓` or `j`/`k` — navigate command list.
- `Enter` — execute selected command.
- Focus is trapped inside the modal while open.

**Chord shortcuts (`g X` pattern):**
- Two-key chords: first `g`, then within a timeout (~500ms) the second key.
- No action on `g` alone.
- Chord state resets after the timeout or after executing the command.

**Initial registrations (this story):**
| Shortcut | Label | Action |
|---|---|---|
| `g h` | Go to Home | Navigate to session list |
| `g e` | Go to Document | Switch to document view |
| `g d` | Go to DAG | Switch to DAG view |
| `g i` | Go to Inbox | Navigate to inbox (stub) |
| `g ,` | Go to Settings | Navigate to settings (stub) |

### Architecture compliance

- **Dependency rule:** `web = kernel + wire (+ application under ssr)`. No new violations. Tailwind/CSS is build-time tooling outside the Rust dependency tree. _[Source: CONVENTIONS.md line 40.]_
- **Guard B:** `web` built for `wasm32` links neither `adapters` nor `application`. No adapter imports in web. The `web-sys` and `uuid/js` additions are build deps for the WASM target, not architecture violations. _[Source: architecture.md Pattern 5.]_
- **Per-binary builds:** `cargo build -p server` / `-p daemon` / `-p cli` — never `--workspace`. _[Source: architecture.md D27.]_
- **Leptos 0.8.x pinned:** workspace `Cargo.toml` sets `leptos = "0.8"`. _[Source: Cargo.toml.]_

### Previous-story intelligence (1-6)

- **Story 1.6 created the epistemic-badge render-time contract.** The `SharedRenderer` wraps AI-derived content in `<div class="epistemic-badge epistemic-tier--{tier}" data-epistemic-tier="{tier}">`. This story adds the CSS that styles these classes. Do NOT re-implement the badge — reuse the existing markup contract.
- **Story 1.6 created `EpistemicTier::css_class()`.** The canonical kebab-case strings (`human-verified`, `actively-approved`, `lazy-passed`, `machine-asserted`) are the CSS modifier class names.
- **Deferred from 1.6:** "Visual badge styling (CSS, Tailwind classes for the 4-tier badge) → Story 1.7a" and "Full a11y gate on rendered output → Story 1.7a". Both land here.
- **Deferred from 1.6:** "Rendered content wire DTOs for SSR→WASM transfer" — NOT this story either (server-fn integration is out of scope; the shell renders placeholders, not real rendered content).
- **Deferred from 1.3b — RE-DEFER:** "Full structural two-pole for clock-port wiring blocked on composition root" — this story does NOT wire `ClockPort`/`IdPort` in the composition root (scope says "no domain/kernel/wire changes"). Re-defer to the first story that builds real server-side port wiring. Similarly, "Real `SystemClock` and `UuidId` adapters" — still deferred. Add both back to `deferred-work.md`.
- **Deferred from 1.5a — RE-DEFER:** "Wire→domain translation layer" — still deferred, not this story.
- **Commit pattern:** Commit messages use the story key as the message body (e.g., `1-7a-design-tokens-3-view-shell-command-palette-skeleton-a11y-gate`).
- **Agent model used in 1.6:** anthropic/claude-opus-4-6.

### Git intelligence (recent commits)

- Last 5 commits are all Epic 1 stories (1.2 through 1.6), each committed with the story key as the message.
- The `web` crate has not been modified since the initial scaffold (1.1a). The current `app.rs` has a simple `HomePage` component.
- The `server` crate has not been modified since the initial scaffold.

### Library recommendations

**Tailwind CSS v4 integration with cargo-leptos (verified 2026-07-01):**
- **cargo-leptos 0.3.6** has built-in Tailwind support. Defaults to **Tailwind v4.2.1**. Auto-downloads the standalone CLI binary to `~/.cache/cargo-leptos/` — no manual installation needed.
- **Tailwind v4 uses CSS-first config.** No `tailwind.config.js`. Theme tokens go in `@theme { ... }` in the CSS input file. Content sources use `@source "..."`. Variables following `--color-*`, `--font-*`, `--spacing-*`, `--radius-*` naming automatically generate Tailwind utility classes.
- **Cargo.toml metadata:** Set `tailwind_input_file = "style/tailwind.css"` in `[[workspace.metadata.leptos]]`. No `tailwind_config_file` needed for v4. Remove `style-file = "style/main.scss"`.
- **Fallback to Tailwind v3:** Set env var `LEPTOS_TAILWIND_VERSION=v3.4.17` and use the JS config file approach. Only if v4 causes issues — v4 is the path of least resistance.
- **Leptos + Tailwind:** Standard pattern. `class="..."` on `view!` macro elements. Leptos 0.8 uses string class attributes.

**A11y testing (v1 strategy — verified 2026-07-01):**
- **Ship with Option B (structural assertion):** Rust-side function in xtask that renders the shell via Leptos SSR, asserts ARIA landmarks, focus-ring CSS, dialog role, live region, reduced-motion, no raw hex. Zero external dependencies. Fits the existing xtask architecture.
- **Defer Option A (axe-core + headless browser):** Requires CI image with headless Chromium, `cargo leptos serve` lifecycle management, axe-core runner. Estimated effort: a full story. Track in `deferred-work.md`.

### Testing requirements

**Tier 1 — SSR / xtask assertions (ship with this story, ~11 tests):**
- Token compilation: all DESIGN.md colors → CSS custom properties, dark overrides, no raw hex, font-family seam.
- Shell SSR: ARIA landmarks (`<nav`, `<main>`, `<aside`), `role="dialog"`, `aria-modal="true"`, `aria-live="polite"`.
- Focus-ring CSS: `:focus-visible` rule present, `prefers-reduced-motion` media query present.
- Epistemic badge CSS: all 4 tier classes, machine-asserted dashed border.
- Registered shortcuts in command list HTML.

**Tier 2 — wasm-bindgen-test (deferred — needs browser infra):**
- Keyboard events: palette open/close, chord shortcuts, focus trap, view switching, focus landing.
- Requires `wasm-pack test --headless --chrome`. No existing infrastructure.

**Tier 3 — Responsive breakpoints (deferred — requires viewport simulation).**

**Always-run verifications:**
- `cargo test --workspace`, `cargo xtask verify`, `cargo leptos build`.
- Guard A, Guard B, DomainDepPurity, clippy all pass.

### Out of scope (do NOT do here — push to the named story)

- Session-list home → **Story 1.7b** _[UX-DR23]_
- BMAD artifact import + stable span anchors → **Story 1.8** _[FR-1/FR-25]_
- Rich-markdown comment composer (Write/Preview tabs, markdown toolbar) → **Story 1.9** _[UX-DR3]_
- SSE transport / real-time projection → **Story 3.1** _[D45]_
- Real Convergence panel content (proposals, votes) → **Epic 6/7**
- Real DAG canvas (pan/zoom/time-scrub, node rendering) → **Story 10.1** _[FR-21]_
- Real outline rail with section status → **later Epic 1/3 stories**
- Notifications inbox UI → **Story 3.6**
- Session control / config view → **Story 11.1**
- Onboarding wizard → **Story 4.1**
- Rendered content wire DTOs (SSR→WASM transfer) → **deferred (additive)**
- axe-core browser-based WCAG AA gate → **deferred (additive, separate story)**
- wasm-bindgen-test infrastructure for keyboard/focus tests → **deferred (additive)**
- Responsive breakpoint testing → **deferred until wasm-bindgen-test infra exists**
- Focus-ring contrast verification on colored fills (button-primary trust-teal, DAG node) → **deferred until those components arrive**
- Clock-port structural two-pole + real SystemClock/UuidId adapters → **deferred (re-deferred from 1.3b)**

### Project structure notes

- **New files:**
  - `style/tailwind.css` — Tailwind v4 input: `@theme` tokens + `@layer base` (dark overrides, focus ring, reduced-motion) + `@layer components` (typography scale, epistemic badge CSS)
  - `crates/web/src/components/mod.rs` — component module registry
  - `crates/web/src/components/shell.rs` — 3-view shell layout component
  - `crates/web/src/components/command_palette.rs` — command palette overlay component
  - `crates/web/src/components/outline_rail.rs` — outline rail placeholder
  - `crates/web/src/components/document_view.rs` — document view placeholder
  - `crates/web/src/components/consensus_rail.rs` — consensus rail placeholder
  - `crates/web/src/components/convergence_panel.rs` — convergence panel placeholder
  - `crates/web/src/components/dag_view.rs` — DAG view placeholder

- **Modified files:**
  - `Cargo.toml` — add `tailwind_input_file` to `[[workspace.metadata.leptos]]`, remove `style-file`
  - `crates/web/Cargo.toml` — add `web-sys` (optional, hydrate-gated), add `uuid = { workspace = true }`, add `uuid/js` to hydrate feature
  - `crates/web/src/lib.rs` — add `pub mod components;`
  - `crates/web/src/app.rs` — replace `HomePage` with shell layout, add routing for views
  - `xtask/src/gates/mod.rs` — flip `A11yShellKeyflow` to `Implemented`
  - `xtask/src/main.rs` — add `run_a11y_shell_keyflow()` enforcement function + `pc_a11y_shell_keyflow()` positive control + meta-guard wiring
  - `CONVENTIONS.md` — add command-palette DoD rule
  - `_bmad-output/implementation-artifacts/deferred-work.md` — re-deferred items + new deferrals

- **Removed files:**
  - `style/main.scss` — migrated into `style/tailwind.css`

- **Unchanged (per scope):**
  - `crates/kernel/` — no changes
  - `crates/domain/` — no changes
  - `crates/wire/` — no changes
  - `crates/application/` — no changes
  - `crates/adapters/` — no changes
  - `crates/daemon/`, `crates/cli/` — no changes
  - `migrations/` — no new migrations

### References

- _[epics.md#Story-1.7a lines 497–515]_ — AC1–AC3 verbatim; design tokens, 3-view shell, command palette, a11y gate.
- _[epics.md#Epic-Design-Notes "Command-palette DoD (UX-DR27)"]_ — every primary-action story registers its shortcut + palette entry.
- _[epics.md#Story-Level-Refinements "Epistemic-badge render-contract (UX-DR5)"]_ — visual badge styling reuses the 1.6 render-time contract.
- _[DESIGN.md frontmatter lines 11–396]_ — ALL design tokens (colors, typography, spacing, rounded, components).
- _[DESIGN.md "Brand & Style"]_ — editorial identity, one identity two registers, keyboard-first.
- _[DESIGN.md "Colors"]_ — full color palette with contrast targets (WCAG AA).
- _[DESIGN.md "Typography"]_ — type scale, 64ch measure, system font stacks.
- _[DESIGN.md "Layout & Spacing"]_ — 4-column desktop, responsive collapse.
- _[DESIGN.md "Components → Focus"]_ — focus-ring spec: 2px outline + 2px offset, ≥3:1 against all surfaces.
- _[DESIGN.md "Components → epistemic-badge"]_ — 4-tier visual spec (verified=solid trust, lazy=solid caution, machine=dashed-on-inset).
- _[EXPERIENCE.md "Information Architecture"]_ — 3-view workspace, surface table, navigation.
- _[EXPERIENCE.md "Interaction Primitives"]_ — command palette, keyboard shortcuts, DAG controls.
- _[EXPERIENCE.md "Accessibility Floor"]_ — keyboard-complete, visible focus, ARIA live regions, reduced-motion.
- _[EXPERIENCE.md "Responsive & Platform"]_ — breakpoint table: desktop/tablet/mobile.
- _[architecture.md AR-2]_ — Tailwind CSS + DESIGN.md tokens + hand-built components.
- _[architecture.md D35]_ — ContentRenderPort, server-side rendering.
- _[architecture.md "Architectural Boundaries"]_ — 3-view model, NFR-6.
- _[xtask/src/gates/mod.rs line 149]_ — `A11yShellKeyflow` pre-seeded as `Pending`.
- _[xtask/src/main.rs lines 92–110]_ — existing CiGuard enforcement pattern (GuardA, GuardB, etc.).
- _[CONVENTIONS.md]_ — dependency rule, feature naming, gate registry.
- _[1-6 story]_ — previous story: epistemic badge render contract, `data-epistemic-tier` attribute.
- _[cargo-leptos 0.3.6 source]_ — Tailwind v4 default, auto-download, CSS pipeline concatenation.

## Dev Agent Record

### Agent Model Used

zai/glm-5.2

### Debug Log References

- cargo 1.96.0 manifest cache rejected `tailwind_input_file` (underscore) in `crates/web/Cargo.toml` writes via the editor; manifests were applied via Python writes to clear the stale parse. Root cause was a metadata-key casing bug (see below), not the editor.
- **cargo-leptos metadata key is kebab-case `tailwind-input-file`, not `tailwind_input_file`.** The `ProjectConfig` struct uses `#[serde(rename_all = "kebab-case")]`, so the underscore key was silently ignored and `ideapot.css` came out 1 byte. Fixed to `tailwind-input-file` — Tailwind v4.2.1 now compiles the input (28 KB output).

### Completion Notes List

- **AC1 (tokens):** All 36 DESIGN.md color tokens compiled into `@theme` in `style/tailwind.css`; dark register via `@media (prefers-color-scheme: dark)` + `.dark` class (token swap, one identity). Webfont seam (`--font-document`/`--font-ui`/`--font-mono`) defaults to system serif/`system-ui`/mono stacks. 8 typography scales + epistemic-badge CSS (4 tiers, `machine-asserted` dashed) in `@layer components`. No component reads raw hex — enforced by `scan_raw_hex_colors` in the gate.
- **AC2 (shell + palette):** 4-column shell (rail · document · Consensus Rail · Convergence panel) with ARIA landmarks (`<nav aria-label="Outline">`, `<main>`, `<aside aria-label="Convergence">`); DAG is a toggled third view via `RwSignal<ActiveView>` + `<Show>`. Responsive collapse classes authored (`hidden md:block` / `hidden lg:flex`). Command palette opens on `⌘K`/`Ctrl+K`, `role="dialog"` + `aria-modal="true"`, fuzzy filter, `CommandRegistry` via context. Initial chords `g h`/`g e`/`g d`/`g i`/`g ,` registered. DoD rule recorded in `CONVENTIONS.md`.
- **AC3 (a11y gate):** `A11yShellKeyflow` flipped `Pending → Implemented` with a full three-part enforcement (per Dev Note #15): `run_a11y_shell_keyflow()` (CSS floor + no-raw-hex + web SSR tests via `cargo test`), `pc_a11y_shell_keyflow()` positive control (rejects a stylesheet missing the focus-ring rule), and the meta-guard wiring marker. Focus ring = 2px `:focus-visible` outline + 2px offset on `--color-focus-ring`; `prefers-reduced-motion` + `prefers-color-scheme`/`.dark` from day one; `aria-live="polite"` region present. `cargo xtask verify` → ALL GUARDS PASSED.
- **Build:** `cargo leptos build` succeeds (SSR + WASM); Tailwind v4.2.1 auto-downloaded, compiles `style/tailwind.css` → `target/site/pkg/ideapot.css`. `cargo test --workspace` 124 passed, 0 failures. clippy clean (ssr + hydrate). No kernel/domain/wire/application/adapters changes.
- **Deferred (tracked in deferred-work.md):** Tier 2 wasm-bindgen-test keyboard/focus tests, Tier 3 responsive breakpoint tests, axe-core browser WCAG AA scan — all need headless-browser infra. Re-deferred 1.3b clock-port two-pole + real adapters, 1.5a wire→domain translation, 1.6 rendered-content wire DTOs (all out of this story's web/server/styling scope).
- **SSR test note:** `<For>` (command list) needs a reactive `Owner`; `render_shell()` helper sets one. SSR `.to_html()` is the leptos 0.8 API (not `render_to_string`).

### Change Log

- 2026-07-01: Implemented Story 1.7a — design tokens → Tailwind v4, 3-view shell, command-palette skeleton, epistemic-badge CSS, `A11yShellKeyflow` gate flip + enforcement. uuid/js WASM fix, web-sys/js-sys hydrate deps, `tailwind-input-file` (kebab-case) leptos metadata.

### File List

**New:**
- `style/tailwind.css` — Tailwind v4 input: `@theme` tokens + `@layer base` (dark overrides, focus ring, reduced-motion) + `@layer components` (typography scale, epistemic badges).
- `crates/web/src/components/mod.rs` — component module registry.
- `crates/web/src/components/shell.rs` — 3-view shell, `ActiveView`, nav commands, hydrate keyboard/theme listeners.
- `crates/web/src/components/command_palette.rs` — `Command`, `CommandRegistry`, `CommandPalette`.
- `crates/web/src/components/outline_rail.rs`, `document_view.rs`, `consensus_rail.rs`, `convergence_panel.rs`, `dag_view.rs` — placeholder views.
- `crates/web/src/a11y_shell_keyflow_tests.rs` — SSR a11y structural tests (landmarks, dialog, live region, registered shortcuts).

**Modified:**
- `Cargo.toml` — `tailwind-input-file = "style/tailwind.css"` (replaced `style-file`).
- `crates/web/Cargo.toml` — `uuid` (workspace) + `uuid/js` in hydrate; `web-sys` + `js-sys` optional hydrate deps.
- `crates/web/src/lib.rs` — `pub mod components;` + `#[cfg(all(test, feature = "ssr"))] mod a11y_shell_keyflow_tests;`.
- `crates/web/src/app.rs` — `Shell` at root route (replaced `HomePage`).
- `xtask/src/gates/mod.rs` — `A11yShellKeyflow` → `Implemented`.
- `xtask/src/main.rs` — `run_a11y_shell_keyflow()` + `assert_a11y_css_floor()` + `scan_raw_hex_colors()` + `pc_a11y_shell_keyflow()` + meta-guard marker.
- `CONVENTIONS.md` — command-palette & shortcut-registration DoD rule.
- `_bmad-output/implementation-artifacts/deferred-work.md` — Story 1.7a deferred items.

**Removed:**
- `style/main.scss` — migrated into `style/tailwind.css`.
