# Spine Pair Review — IdeaPot

## Overall verdict

A strong, internally coherent contract: canonical DESIGN.md shape, all three sources resolve, every `{path.to.token}` and component reference resolves, and the editorial-identity + epistemic-honesty thesis is extractable cleanly. Two gap classes stop a *fully* clean source-extraction: (a) component coverage is one-sided for several load-bearing surfaces — the first-class DAG canvas, mediation panel, orphan tray, and command palette have IA/behavioral presence but no matching visual/component anatomy; (b) the accessibility contract has a dangling deferral — EXPERIENCE sends contrast to DESIGN, which states *no* contrast targets — compounded by a dark-mode color collision (`presence-dark` == `pending-dark`) that contradicts an explicit Do/Don't. Adequate, not broken; fix the contrast deferral and the DAG/mediation/orphan visual specs before architecture leans on them.

## 1. Flow coverage — adequate

Checked: all three UJs (UJ-1 Daniel / UJ-2 Priya / UJ-3 Mina) have a Key Flow; each has a named protagonist in bold, numbered steps (5 each), and an explicit **Climax** beat. UJ→flow mapping is 1:1 and faithful to the research digest. Names verbatim (Daniel tech lead, Priya senior architect, Mina junior engineer).

### Findings
- **medium** No flow has an explicit failure path, yet all three have an applicable one and the spine's own reference examples (`experience-example-shadcn.md`, `-mobile.md`) consistently end with a `Failure:` line (EXPERIENCE.md Key Flows, lines 182-205). Applicable failures: Daniel — round closes with *silence*/carry-over when nothing grounds (NFR-5/FR-19); Mina — Delivery Receipt never confirmed → item defers/escalates (FR-18); Priya — section-reopen on genuinely-new evidence (folded into the climax, but not as a failure branch). *Fix:* add a one-line `Failure:` branch to each flow naming the honest degraded outcome.
- **low** Priya's reopen edge (FR-19) is buried inside the climax sentence rather than called out (line 196). *Fix:* split it to its own step or a `Failure:`/edge line so story-dev can trace FR-19 to a discrete beat.

## 2. Token completeness — adequate

Checked: 52 color tokens (26 light + 26 dark, all with hex). Every DESIGN.md body ref and every EXPERIENCE.md `{colors|typography|spacing|rounded.*}` ref resolves to a frontmatter token; all `{components.*}` refs resolve to a Components entry. `rounded`/`spacing`/`typography` refs all resolve. No missing hex, no missing light/dark pairs (no critical). No `[ASSUMPTION]` tags.

### Findings
- **high** EXPERIENCE.md Accessibility Floor defers contrast to DESIGN ("visual contrast lives in `DESIGN.md`", lines 109/113) and the product is "regulated-bones / audit-legible," but DESIGN.md states **no** contrast target or ratio for any load-bearing combo. The riskiest combos are exactly the epistemic ones: `machine-asserted` = `ink-soft` `#6C6860` on `surface-inset` `#ECE4D6` (DESIGN.md line 279), `lazy-passed` `caution` amber `#B0822C` text, `doc-ink` on `surface-base`. *Fix:* add explicit AA/AAA targets (e.g. "≥4.5:1 body, ≥3:1 large/badge") and state the ratio for the machine-asserted and caution-on-paper combos in both light and dark.
- **medium** `presence-dark` (`#BC8CFF`) is byte-identical to `pending-dark` (`#BC8CFF`) (frontmatter lines 47, 49). This contradicts the explicit rule "Let presence share a hue with consensus or epistemic state" / "presence... must never share a hue with consensus or epistemic state" (Do's-and-Don'ts line 297; Colors line 222) — `pending` is a consensus-rail-segment ramp color (`consensus-rail-segment.pending`). In dark mode a live cursor and an "awaiting-you" segment are color-indistinguishable. Light is fine (`#8A7DB0` vs `#7A4FB5`); the collision is dark-only and undisclosed in the decision log. *Fix:* give `pending-dark` its own muted-violet value distinct from `presence-dark`.
- **low** `rule-strong` / `rule-strong-dark` (frontmatter lines 35-36) are defined but never referenced by any `{token}` and never storied in the Colors/Elevation prose — orphan tokens. Additionally `rule-strong-dark` (`#3D444D`) == `weight-untrusted-dark` (`#3D444D`), so the low-weight epistemic segment reads as a border in dark. *Fix:* reference `rule-strong` (the tables already imply a "1.5px rule" — line 239) or drop it; split the dark collision.
- **low** Other intentional-looking hex collisions are undocumented: `conflict` `#9B4A2F` == `code-kw` `#9B4A2F` (every light-theme code keyword wears the hard-conflict hue), `ink-dark` == `doc-ink-dark` (`#C9D1D9` — collapses the "doc ink a hair softer" rationale of line 210 in dark), `code-type-dark` == `code-num-dark` (`#79C0FF`). The decision log discloses only the `conflict`-reuses-brick derivation, not the `code-kw` clash. *Fix:* note these as accepted in the decision log or split them, since "every non-neutral hue means something" is the stated thesis.

## 3. Component coverage — thin

Checked: 7 frontmatter components each have a DESIGN.md Components row (`button-primary`, `comment-card`, `proposal-card`, `epistemic-badge`, `vote-token`, `consensus-rail-segment`, `lens-toggle`). EXPERIENCE Component Patterns table covers Comment thread, Proposal/Variant card, Vote budget, Consensus Rail, Lens toggle, Orphan tray, Mediation panel. The 5 carried by `{components.*}` refs cross-resolve cleanly. The misses are surfaces named in one spine with no counterpart in the other.

### Findings
- **medium** **Provenance DAG canvas** is repeatedly called a "first-class third view" (IA line 32, DESIGN Layout line 245, decision log) but has **no** DESIGN.md Components row and **no** EXPERIENCE Component Patterns row — it lives only in IA + Interaction Primitives (pan/zoom/scrub) + Convergence Lenses. No node/edge anatomy, no time-scrubber control spec, no structure for the "accessible text alternative" promised at line 116. *Fix:* add a DESIGN component (node/edge/scrubber visuals) and an EXPERIENCE Component Patterns row.
- **medium** **Mediation panel** has an EXPERIENCE behavioral row (line 71, FR-12) but no DESIGN.md visual spec/token — "competing grounded positions side by side" is unspecified visually. *Fix:* add a DESIGN Components row (or fold into proposal-card) defining the side-by-side layout.
- **medium** **Orphan tray** has an EXPERIENCE row + IA surface (lines 36, 70) but no DESIGN visual spec/token. It is a load-bearing trust surface ("never silently dropped", D4/FR-2). *Fix:* add a DESIGN Components row (banner + tray-item with original-quote treatment).
- **medium** **Command palette** is "the keyboard center of gravity" / "everywhere `⌘K`" (IA line 37, Interaction Primitives line 94) but has no DESIGN visual anatomy (only mentioned as a shadowed overlay, line 259) and no EXPERIENCE Component Patterns row. *Fix:* add result-list / fuzzy-match / preview anatomy in both spines.
- **low** `button-primary` has a DESIGN visual row but no EXPERIENCE Component Patterns row (its commit/optimistic behavior is only implied via `⌘↵`). `epistemic-badge` is specified behaviorally in Epistemic & Trust Patterns/State but not in the Component Patterns *table* proper. *Fix:* add brief behavioral rows or accept the cross-section placement explicitly.
- **low** Dashboard **session row** and the **cost-ledger chip/fact** appear in IA and State (lines 24, 28) but have no anatomy in either spine — comparable to the reference examples' "Task row". *Fix:* add a session-row component (progress, ratified count, cost, awaiting-you) and a cost-fact treatment.

## 4. State coverage — adequate

Checked surfaces (IA): Dashboard, Workspace, Document editor, Convergence panel, DAG canvas, Notifications inbox, Session Config/Constitution, Provenance export, Orphan tray, Command palette. State Patterns strongly covers the product-differentiating states: optimistic-pending (comment + vote), authoritative-body, applying, silence (empty), pseudo-consensus/fragile, lazy-passed, cold-load, SSI/transient-error, graceful-degradation, awaiting-you. Optimistic, applying, silence, cold-load, and error are all present.

### Findings
- **medium** No connection-loss / WebSocket-drop / reconnect / stale-projection state. The app renders "projection deltas over WebSocket" (Foundation line 18) — a dropped socket is the most likely real failure, yet only model-provider "graceful degradation" (line 87) is covered, which is a different event. *Fix:* add a State row for socket loss (stale banner, reconnect, read-only-until-resync).
- **medium** No permission-denied / ACL-hidden treatment in State Patterns. FR-26's ACL effect (hidden content/comments) is referenced as "within ACL" (lines 65, 123) but the presentation (hidden vs blocked screen) is unspecified — the reference examples specify this explicitly. *Fix:* add a State row (hidden-from-view, no blocked screen).
- **medium** No focus state / focus-ring visual anywhere (confirmed: zero focus-ring spec in either spine). For a keyboard-first, audit-legible product with hand-built (non-shadcn) components, the focus indicator is load-bearing (WCAG 2.4.7) and cannot be inherited. *Fix:* define a focus-ring token/treatment in DESIGN and reference it from Accessibility Floor.
- **low** No Dashboard first-run / zero-sessions empty state. Silence covers "no grounded proposal," not "no sessions yet" — the first surface a new user sees. *Fix:* add an honest zero-sessions empty state (no hype, per Voice rules).

## 5. Visual reference coverage — adequate

Inventory: `.working/` = `direction-editorial.html`, `direction-dark.html`, `direction-technical.html`, `research-digest.md`. `imports/` empty (no user visuals — correct). No `mockups/`/`wireframes/` yet (expected: promotion happens post-review). EXPERIENCE IA links editorial (canonical) + dark and states "Spine wins on conflict" once (line 42) — correct and singular.

### Findings
- **medium** DESIGN.md — the *visual* spine — contains no inline visual-reference link at all. The canonical editorial mockup (`.working/direction-editorial.html`) is referenced only from EXPERIENCE. *Fix:* add a `→ Composition reference: .working/direction-editorial.html (canonical), direction-dark.html (dark register). Spine wins on conflict.` near DESIGN Brand & Style or Components.
- **low** References are global (one IA link), not per-section/per-state. The decision log says all three directions embody the silence/fragile/lazy-passed variants, but State Patterns rows don't link the mockup that shows each. *Fix:* link the relevant direction file from the silence/fragile/lazy-passed State rows.
- **low** `.working/direction-technical.html` is an orphan (the rejected direction — expected, but unlinked and unmentioned in the spines). *Fix:* optional one-line note in the decision log that it is retained as rejected exploration only.

## 6. Bloat & overspecification — adequate

No material overspecification; the density tracks genuine product complexity (10-agent convergence engine vs the simpler reference examples). Color tokens are nearly all load-bearing (semantic epistemic vocabulary).

### Findings
- **low** The Consensus Rail and the silence/epistemic-tier concepts are restated across five places — DESIGN Layout (245-247), Components (283), EXPERIENCE Component Patterns (68), State Patterns (82-84), Epistemic & Trust Patterns (122-127), and the dedicated Convergence Lenses & Consensus Rail section (148-156). Each adds a facet, so it is acceptable, but it is the one tightenable area. *Fix:* let the dedicated section own the concept and reduce the others to a back-reference.

## 7. Inheritance discipline — strong

All three frontmatter `sources:` resolve on disk (prd.md, architecture.md, brief.md — verified; addendum referenced in the decision log also exists). UJ names are verbatim from the research digest. Every EXPERIENCE token ref resolves to a DESIGN token. Component identity holds across files via `{components.*}` refs. No findings of consequence.

### Findings
- **low** Component Patterns row labels ("Comment thread", "Vote budget", "Lens toggle") differ from the frontmatter component names (`comment-card`, `vote-token`, `lens-toggle`), but each row carries the bridging `{components.*}` ref, so resolution is unambiguous — same pattern the reference examples use. No change required; noted for the cross-ref auditor.

## 8. Shape fit — strong

DESIGN.md body follows the canonical order exactly: Brand & Style → Colors → Typography → Layout & Spacing → Elevation & Depth → Shapes → Components → Do's and Don'ts. EXPERIENCE.md has all required defaults (Foundation, IA, Voice and Tone, Component Patterns, State Patterns, Interaction Primitives, Accessibility Floor, Key Flows). Triggered Responsive & Platform is present (multi-surface). Invented sections (Epistemic & Trust Patterns, Real-time & Async Patterns, Markdown & Diagram Rendering, Convergence Lenses & Consensus Rail) each earn their place against the product's differentiators. No findings.

## Mechanical notes

- **Sources:** all resolve — `prds/prd-IdeaPot-2026-06-20/prd.md`, `architecture.md`, `briefs/brief-IdeaPot-2026-06-20/brief.md` (+ `addendum.md`) exist.
- **Token resolution:** 100% — every body `{token}` in DESIGN.md and every `{...}` in EXPERIENCE.md resolves to a frontmatter definition. Only unused-definition orphans are `rule-strong` / `rule-strong-dark`.
- **Hex collisions (byte-identical across distinct token names):** `presence-dark`=`pending-dark` `#BC8CFF` (rule-violating, §2); `rule-strong-dark`=`weight-untrusted-dark` `#3D444D`; `conflict`=`code-kw` `#9B4A2F`; `ink-dark`=`doc-ink-dark` `#C9D1D9`; `code-type-dark`=`code-num-dark` `#79C0FF`.
- **Name consistency:** Component Patterns row names are behavioral groupings, not 1:1 token names, but all bridge via `{components.*}` — no broken cross-refs.
- **Mermaid:** none present. "mermaid" appears only as prose ("mermaid-class", "mermaid diagrams"); zero fenced code blocks in either spine; Key Flows are prose-numbered (matches reference convention). Nothing to validate.
- **Frontmatter:** DESIGN.md and EXPERIENCE.md both carry `name`/`status`/`created`/`updated`/`sources`; DESIGN.md adds `description`. Both `status: draft` (consistent; reference examples use `final` once promoted).
- **Broken cross-refs:** none found. One soft dangling deferral: EXPERIENCE→DESIGN for contrast targets that DESIGN does not provide (§2 high).
