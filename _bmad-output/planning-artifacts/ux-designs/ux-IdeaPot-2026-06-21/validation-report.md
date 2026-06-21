# Validation Report — IdeaPot

- **DESIGN.md:** `_bmad-output/planning-artifacts/ux-designs/ux-IdeaPot-2026-06-21/DESIGN.md`
- **EXPERIENCE.md:** `.../EXPERIENCE.md`
- **Rubric:** `review-rubric.md` · **Extra reviewers:** `review-accessibility.md`, `review-trust-epistemic.md`
- **Run at:** 2026-06-21

## Synthesis

A strong, internally coherent contract: canonical DESIGN.md shape, all three sources resolve, every `{path.to.token}` and component reference resolves, and the editorial-identity + epistemic-honesty thesis is extractable cleanly. Two gap classes stop a *fully* clean source-extraction: (a) component coverage is one-sided for several load-bearing surfaces — the first-class DAG canvas, mediation panel, orphan tray, and command palette have IA/behavioral presence but no matching visual/component anatomy; (b) the accessibility contract has a dangling deferral — EXPERIENCE sends contrast to DESIGN, which states *no* contrast targets — compounded by a dark-mode color collision (`presence-dark` == `pending-dark`) that contradicts an explicit Do/Don't. Adequate, not broken; fix the contrast deferral and the DAG/mediation/orphan visual specs before architecture leans on them.

The accessibility and trust/epistemic lenses sharpen the picture from "thin in places" to "the highest-risk surface is partly broken at the token level," and they converge hard. All three reviewers independently flagged `presence-dark` == `pending-dark` (`#BC8CFF`): a decorative live-cursor and an actionable "awaiting-you" state are pixel-identical in dark, violating the spine's own "presence must never share a hue with consensus or epistemic state" rule. Both the rubric and accessibility passes land on the same epistemic-badge token defect — the badge tier the product calls its "single most important color rule" defers contrast that is never stated, and at the measured values `lazy-passed` (2.74:1) and `machine-asserted` (4.39:1) fail AA in the canonical light register — while the trust reviewer finds the same badge structurally erases the demotion (dashed-on-inset applied at the component root, to *every* tier). Add the accessibility-only escalations (no focus-indicator token at all for a keyboard-first product; the DAG canvas is a keyboard trap as specified; `prefers-reduced-motion` never mentioned) and the trust-only ones (the Clarification Agent reply wears earned-trust teal; DAG tier is opt-in behind a lens) and the verdict holds: airtight in language, leaky where the tokens are supposed to enforce it — and the leaks all point toward overclaiming.

## Per-category verdicts

| # | Category | Verdict |
|---|----------|---------|
| 1 | Flow coverage | Adequate |
| 2 | Token completeness | Adequate |
| 3 | Component coverage | **Thin** |
| 4 | State coverage | Adequate |
| 5 | Visual reference coverage | Adequate |
| 6 | Bloat & overspecification | Adequate |
| 7 | Inheritance discipline | Strong |
| 8 | Shape fit | Strong |

## Severity counts (deduped across reviewers)

| Severity | Count |
|----------|-------|
| Critical | 3 |
| High | 7 |
| Medium | 21 |
| Low | 16 |
| **Total** | **47** |

### Findings raised independently by 2+ reviewers

- **presence-dark == pending-dark (`#BC8CFF`)** — *all three* reviewers (rubric §Token medium · accessibility high · trust high). Counted once at **high**. Only triple-convergence.
- **Focus-indicator token undefined** — rubric §State (medium) + accessibility (critical). Counted once at **critical**.
- **Epistemic-badge contrast on `surface-inset`** — rubric §Token (high, dangling deferral) + accessibility (critical, measured AA failures). Counted once at **critical**.
- **Naive-vs-weighted dual-bar leans on color** — accessibility (low) + trust (medium). Counted once at **medium**.
- **No honest empty / first-run / zero-session state** — rubric §State (low) + trust (low). Counted once at **low**.

---

## Critical (3)

### Focus-indicator token undefined
- **Source:** Accessibility (critical) + Rubric §4 State coverage (medium) — *raised by 2 reviewers*
- **Location:** DESIGN.md (no `focus` token); EXPERIENCE.md §Accessibility Floor
- **Issue:** No focus-indicator token or focus-visible spec exists anywhere (WCAG 2.4.11/2.4.13). EXPERIENCE names focus *order* but never focus *appearance*. For a "keyboard-first" thesis the visible focus ring is the single most important pixel and it is undefined; on the warm low-chrome cream palette a default browser outline will be near-invisible. Hand-built (non-shadcn) components cannot inherit it.
- **Fix:** add a `focus-ring` token pair (light + dark) at ≥3:1 against every surface it lands on, specify a 2px offset ring on all interactive elements, and make focus-visible a first-class component state; reference it from the Accessibility Floor.

### Epistemic-badge text fails AA / contrast never stated
- **Source:** Accessibility (critical) + Rubric §2 Token completeness (high) — *raised by 2 reviewers*
- **Location:** DESIGN.md `{components.epistemic-badge}` on `surface-inset` `#ECE4D6`; EXPERIENCE 109/113 → DESIGN.md (none)
- **Issue:** EXPERIENCE defers contrast to DESIGN ("regulated-bones / audit-legible"); DESIGN states no ratio. Measured in `{typography.ui-label}` (10.5px small → needs 4.5:1): **lazy-passed caution `#B0822C` = 2.74:1 (fail)**, **machine-asserted ink-soft `#6C6860` = 4.39:1 (fail)**, verified `#3F6F66` = 4.53:1 (barely passes). This is DESIGN's self-declared "heart of the product," illegible to low-vision users in the canonical Editorial light register. Dark badges pass.
- **Fix:** add explicit AA/AAA targets (≥4.5:1 body, ≥3:1 large/badge) in both themes; darken `caution`/`ink-soft` for badge text or raise badge font size out of the small-text class; re-verify all three tiers ≥4.5:1 on `surface-inset`.

### Clarification Agent reply wears trust-teal
- **Source:** Trust/Epistemic (critical)
- **Location:** DESIGN.md comment-card lines 275 & 148; EXPERIENCE Component Patterns → Comment thread
- **Issue:** `comment-card.agent-accent: {colors.trust}` with a `{colors.trust}` `◆` avatar. The agent reply is a machine utterance ("what the model said, not what is true") yet wears the color reserved for "genuinely earned trust… where a human reviewed the change against its sources," and carries no epistemic-tier badge. The exact overclaim the product exists to prevent.
- **Fix:** render agent replies in `machine-asserted` styling (neutral `{colors.ink-soft}` + dashed border), drop teal, and stamp the reply with the `machine-asserted` badge.

---

## High (7)

### presence-dark == pending-dark (`#BC8CFF`)
- **Source:** Rubric §2 Token (medium) + Accessibility (high) + Trust/Epistemic (high) — *raised by all 3 reviewers; counted at high*
- **Location:** DESIGN.md frontmatter lines 47 & 49; Don'ts 297; Colors 222
- **Issue:** "presence must never share a hue with consensus or epistemic state," yet `pending` is a semantic consensus-rail-segment color ("awaiting *your* response," actionable) and in dark is byte-identical to decorative zero-weight presence (D21). A live cursor and an "awaiting-you" state are indistinguishable. Light shares the violet family too (`#7A4FB5` vs `#8A7DB0`); undisclosed in the decision log.
- **Fix:** give `presence-dark` (or `pending-dark`) a distinct off-axis hue so the two never resolve to the same value in either theme; pair `pending` with its `◷` marker everywhere it appears.

### epistemic-badge applies dashed-on-inset at the component root — to every tier
- **Source:** Trust/Epistemic (high)
- **Location:** DESIGN.md lines 157–165 vs 216, 279
- **Issue:** Prose makes dashed-neutral-inset the *unique* signature of `machine-asserted` ("the single most important color rule"). As encoded, `human-verified` and `lazy-passed` badges are also dashed-on-inset, so the demotion distinguishing a model utterance from a verified change is structurally erased.
- **Fix:** move `background`/`border-style` to per-tier sub-specs; only `machine-asserted` gets dashed-on-inset; verified/lazy get solid borders on their own grounds.

### DAG canvas is a mouse-only keyboard trap as written
- **Source:** Accessibility (high)
- **Location:** EXPERIENCE §Interaction Primitives; §Accessibility Floor
- **Issue:** DAG pan/zoom is "pointer/scroll" with only `f` fit on the keyboard, and the time-scrubber has no keyboard operability specified. The Accessibility Floor *claims* "DAG scrub" is keyboard-reachable, contradicting the primitive list (flagged risk D-canvas).
- **Fix:** specify arrow-key pan, `+`/`-` zoom, and make the scrubber a native range/slider operable by arrows + Home/End with an `aria-valuetext` reading the timestamp.

### DAG nodes carry epistemic tier only under the Trust lens (opt-in)
- **Source:** Trust/Epistemic (high)
- **Location:** EXPERIENCE Convergence Lenses; §Accessibility
- **Issue:** "Trust — color by epistemic tier" is one of three toggled, non-destructive overlays, so the default DAG view (a first-class trust surface) can display AI-derived applied-change nodes with no visible tier — violating rule 1's "every surface where an applied-change appears carries a tier." The DAG text alternative also omits tier.
- **Fix:** make tier a persistent, always-on node attribute (icon+label) independent of the active lens; the Trust lens should *emphasize* tier, not be the only place it exists.

### Consensus Rail states distinguished by color/opacity alone; adjacent segments fail non-text contrast
- **Source:** Accessibility (high)
- **Location:** `{components.consensus-rail-segment}`; WCAG 1.4.11
- **Issue:** Markers exist only for `!` conflict, `▲` fragile, `◷` awaiting-you; `good`/`disputed`/`untrusted`/`untouched` carry none, and `partial` is "trust at reduced opacity" (opacity is not a non-color encoding). good `#3F6F66` ↔ disputed `#B0822C` = 1.65:1; low-weight `#CFC4B0` ↔ untouched `#ECE4D6` = 1.37:1 — segment boundaries imperceptible. Violates the spine's own "color is never the only signal" floor inside its highest-risk surface.
- **Fix:** give every rail state a distinct shape/texture/marker, replace "reduced opacity" with a patterned fill, and ensure adjacent-segment delta ≥3:1 or add hairline dividers.

### Inline diagrams and math have no text alternative; only the DAG does
- **Source:** Accessibility (high)
- **Location:** EXPERIENCE §Markdown & Diagram Rendering; DESIGN §Typography
- **Issue:** Mermaid diagrams and KaTeX math render "inline in the document body," proposals, and comments with no alt/`desc`/MathML spec. Server-side static SVG without `role="img"`+`aria-label`/`<title>`/`<desc>` is opaque to AT. Critically, user-authored comment diagrams have no alt-text capture mechanism — every pasted diagram is vision-gated content with no author-supplied description.
- **Fix:** require accessible SVG output (title/desc/`role=img`) for all diagrams, MathML or aria for KaTeX, a list/table fallback toggle for any diagram, and an alt-text field in the comment composer.

### Orphan-tray re-anchoring has no keyboard path
- **Source:** Accessibility (high)
- **Location:** EXPERIENCE §State Patterns / §Component Patterns / §Interaction Primitives
- **Issue:** Selecting a *new* span anchor in prose is inherently pointer-shaped and no keyboard gesture is specified. A keyboard-only user can resolve but likely cannot re-anchor — silently excluded from a core "never silently dropped" recovery flow (D4/FR-2).
- **Fix:** specify keyboard re-anchor (focus tray item → enter "re-anchor mode" → caret/shift-select target span → `⌘↵` confirm).

---

## Medium (21)

### Provenance DAG canvas has no component anatomy
- **Source:** Rubric §3 Component coverage (medium)
- **Location:** IA 32; DESIGN Layout 245; decision log
- **Issue:** Repeatedly called a "first-class third view" but has no DESIGN row and no EXPERIENCE Component Patterns row — no node/edge anatomy, no time-scrubber control spec, no structure for the promised accessible text alternative (line 116).
- **Fix:** add a DESIGN component (node/edge/scrubber visuals) and an EXPERIENCE Component Patterns row.

### Mediation panel has a behavioral row but no visual spec/token
- **Source:** Rubric §3 Component coverage (medium)
- **Location:** EXPERIENCE 71 (FR-12); DESIGN (none)
- **Issue:** "Competing grounded positions side by side" is unspecified visually.
- **Fix:** add a DESIGN Components row (or fold into proposal-card) defining the side-by-side layout.

### Orphan tray has an EXPERIENCE row + IA surface but no DESIGN visual spec
- **Source:** Rubric §3 Component coverage (medium)
- **Location:** EXPERIENCE 36, 70; DESIGN (none)
- **Issue:** A load-bearing trust surface ("never silently dropped", D4/FR-2) with no banner/tray-item anatomy.
- **Fix:** add a DESIGN Components row (banner + tray-item with original-quote treatment).

### Command palette has no DESIGN anatomy
- **Source:** Rubric §3 Component coverage (medium)
- **Location:** IA 37; Interaction Primitives 94; DESIGN 259 (overlay mention only)
- **Issue:** The "keyboard center of gravity" ("everywhere `⌘K`") with no result-list / fuzzy-match / preview anatomy in either spine.
- **Fix:** add result-list / fuzzy-match / preview anatomy in both spines.

### No flow has an explicit failure path
- **Source:** Rubric §1 Flow coverage (medium)
- **Location:** EXPERIENCE.md Key Flows, lines 182–205
- **Issue:** All three flows have an applicable failure (Daniel — silence/carry-over when nothing grounds, NFR-5/FR-19; Mina — Delivery Receipt unconfirmed → defer/escalate, FR-18; Priya — section-reopen on new evidence) but none carries a `Failure:` line, unlike the reference examples.
- **Fix:** add a one-line `Failure:` branch to each flow naming the honest degraded outcome.

### No connection-loss / WebSocket-drop / reconnect / stale-projection state
- **Source:** Rubric §4 State coverage (medium)
- **Location:** Foundation 18; State Patterns 87
- **Issue:** The app renders "projection deltas over WebSocket" — a dropped socket is the most likely real failure, yet only model-provider graceful degradation (a different event) is covered.
- **Fix:** add a State row for socket loss (stale banner, reconnect, read-only-until-resync).

### No permission-denied / ACL-hidden treatment in State Patterns
- **Source:** Rubric §4 State coverage (medium)
- **Location:** FR-26; lines 65, 123
- **Issue:** FR-26's ACL effect is referenced as "within ACL" but the presentation (hidden vs blocked screen) is unspecified; reference examples specify this.
- **Fix:** add a State row (hidden-from-view, no blocked screen).

### DESIGN.md contains no inline visual-reference link
- **Source:** Rubric §5 Visual reference coverage (medium)
- **Location:** DESIGN.md (none); `.working/direction-editorial.html`
- **Issue:** The canonical editorial mockup is referenced only from EXPERIENCE; the visual spine carries no pointer to it.
- **Fix:** add "→ Composition reference: .working/direction-editorial.html (canonical), direction-dark.html (dark register). Spine wins on conflict." near DESIGN Brand & Style or Components.

### Code-syntax and caption contrast failures in light
- **Source:** Accessibility (medium)
- **Location:** code-bg `#F4EFE6`; `ink-faint` captions
- **Issue:** `code-com #9A938A` = 2.65:1 (fail), `code-num #A65C2E` = 4.37:1 (fail), code-str/code-type razor-thin. Captions use `ink-faint` italic = 2.86:1 light / 3.77–4.12:1 dark (fail both) though captions are real content. `accent` = 4.02:1, `caution`-text = 3.26:1, `pending`-text = 3.51:1 — all below 4.5:1.
- **Fix:** darken `code-com`, `code-num`, `ink-faint` (captions), and the `accent`/`caution`/`pending` text uses to ≥4.5:1; re-verify the thin code tokens.

### prefers-reduced-motion is never mentioned
- **Source:** Accessibility (medium)
- **Location:** DESIGN §Elevation/§Colors; §Interaction Primitives
- **Issue:** SVG glow on nodes/rail/button, a time-scrub replay animation, and implied transitions, with no reduced-motion path (WCAG 2.3.3 / motion-actuation).
- **Fix:** add a §Accessibility Floor line honoring `prefers-reduced-motion` — disable glow pulsing and replay auto-animation (step the scrubber instead), gate non-essential transitions.

### Modal/overlay focus management underspecified and mis-framed
- **Source:** Accessibility (medium)
- **Location:** §Accessibility Floor
- **Issue:** "`Tab` never traps" — but modals (palette, dialogs, mobile sheets) *should* contain focus while open. Unspecified: focus-into on open, restore-to-trigger on close, landing after a view switch (`g d`/`g e`/`g i`), and handling when the orphan tray or "While You Slept" recap appears.
- **Fix:** state explicit trap-on-open / restore-on-close for every overlay and define focus landing for each `g`-nav target and async-appearing surface.

### No skip-links for the 4-column workspace
- **Source:** Accessibility (medium)
- **Location:** DESIGN §Layout (~212px left rail)
- **Issue:** Keyboard/AT users tab through the persistent rail on every entry; no "skip to document / convergence / DAG" specified.
- **Fix:** add skip-links (or landmark `<nav>`/`<main>`/`<aside>` regions with skip-to-main) as the first focusable elements.

### Live-region coverage has gaps
- **Source:** Accessibility (medium)
- **Location:** §Accessibility Floor vs §State Patterns
- **Issue:** Solid aria-live set, but omits three transitions: orphan-tray banner appearing, optimistic-comment "retrying" reconcile-failure, and SSI transient-retry. A non-visual user can lose a comment to the orphan tray without announcement.
- **Fix:** add these three to the announced set (orphan-tray + retry as `assertive`).

### Left-rail badge vocabulary omits fragile
- **Source:** Trust/Epistemic (medium)
- **Location:** DESIGN Layout 249 vs consensus-rail-segment
- **Issue:** Rail badges are `✓ agreed / ⚠ disputed / ● new / ◷ awaiting you / ○ untouched` — no fragile state — while the Consensus Rail has `▲` fragile. A high-naive/low-weighted section reads as `✓ agreed` in the outline while the rail flags it fragile — the precise pseudo-consensus overclaim the product warns about.
- **Fix:** add a fragile badge to the rail set and reconcile the two marker vocabularies (`!/▲/◷` vs `✓/⚠/●/◷/○`) into one.

### Grounding decay has behavior but no visual demotion
- **Source:** Trust/Epistemic (medium)
- **Location:** EXPERIENCE Epistemic & Trust Patterns (D10/FR-29); DESIGN proposal-card
- **Issue:** "Stale certainty = fabricated certainty" is committed in behavior, but `proposal-card` shows "Grounded · N sources" in trust-teal with no stale variant — a decayed-source proposal keeps a fully teal grounding line.
- **Fix:** define a stale/deprecated grounding token (caution + strikethrough/dashed on the grounding line) so decay is visible, not just asserted.

### human-verified and actively-approved collapse into one teal
- **Source:** Trust/Epistemic (medium)
- **Location:** DESIGN.md 214, 279
- **Issue:** Both tiers map to `{colors.trust}`. The enum deliberately separates "a human checked it against sources" from "the team voted yes," but a vote-approved change wears the verification color — letting approval imply verification.
- **Fix:** visually differentiate (solid teal + check for verified; teal outline / distinct glyph for actively-approved).

### Naive-vs-weighted dual-bar color assignment muddles which measure is trustworthy
- **Source:** Trust/Epistemic (medium) + Accessibility (low) — *raised by 2 reviewers*
- **Location:** DESIGN.md vote-token 281
- **Issue:** *Weighted* agreement is painted `{colors.caution}` (lazy-passed/disputed amber) and *naive* in "cool grey-blue" — an undefined token (no cool-blue in the warm palette). Elsewhere good weighted consensus earns teal; here the trustworthy measure is permanently amber-cautionary. Accessibility adds: only the divergence note is text, so the comparison leans on color alone.
- **Fix:** define the naive color explicitly; render healthy weighted consensus in trust-teal and reserve caution/clay for the *divergence*; label each bar inline ("naive 80% / weighted 55%") and give spent vote tokens a hollow/filled shape difference.

### accent is overloaded across chrome and semantic
- **Source:** Trust/Epistemic (medium)
- **Location:** DESIGN.md 153, 169, 179, 218
- **Issue:** `{colors.accent}` serves proposal-ID (identifier) + `vote-token.spent-color` (chrome) + the fragile warning + `consensus-rail.fragile` — violating "the same hue must never be spent on chrome." Worse in dark: `accent-dark` (`#58E1FF` cyan) is simultaneously the primary commit button fill and the fragile warning, so a pseudo-consensus warning reads in the same color as "this commits."
- **Fix:** split the fragile-warning hue off `accent`; keep warnings warm in both registers; stop spending the warning hue on IDs.

### The ◆ glyph is overloaded
- **Source:** Trust/Epistemic (medium)
- **Location:** proposal-card (teal) & comment-card (teal)
- **Issue:** Marks both the grounded-source trace and the Clarification Agent avatar. A reader cannot tell a grounding marker from an AI agent, and the shared glyph+color binds "AI agent" to the "grounded/trusted" symbol.
- **Fix:** give the agent a distinct, non-trust glyph and color (ties to the critical agent-teal finding).

### Dashboard "ratified count" is tier-blind
- **Source:** Trust/Epistemic (medium)
- **Location:** EXPERIENCE IA (Dashboard row)
- **Issue:** A section ratified via lazy-pass counts identically to a human-verified one, so the dashboard altitude implies more certainty than earned.
- **Fix:** annotate ratified counts by weakest contributing tier, or split lazy-passed from verified in the rollup.

### "While You Slept" recap doesn't specify per-item tier
- **Source:** Trust/Epistemic (medium)
- **Location:** EXPERIENCE Real-time & Async
- **Issue:** The async-dignity premise is honesty about *how* things passed in your absence; a tier-less "3 changes passed" lets lazy-passed read as approved.
- **Fix:** require each recap line to carry its tier badge (especially flag lazy-passed-while-absent).

---

## Low (16)

### No Dashboard first-run / zero-sessions / empty-inbox honest state
- **Source:** Rubric §4 State coverage (low) + Trust/Epistemic (low) — *raised by 2 reviewers*
- **Location:** State Patterns; Voice table
- **Issue:** Silence covers "no grounded proposal," not "no sessions yet" (the first surface a new user sees) or an empty notifications inbox. The Voice table bans "Nothing here yet!" yet no positive honest-empty copy is specified.
- **Fix:** add an honest zero-sessions empty state (no hype, per Voice rules) and extend the silence treatment to inbox-empty.

### Priya's reopen edge (FR-19) is buried inside the climax sentence
- **Source:** Rubric §1 Flow coverage (low)
- **Location:** EXPERIENCE.md, line 196
- **Fix:** split it to its own step or a `Failure:`/edge line so story-dev can trace FR-19 to a discrete beat.

### rule-strong / rule-strong-dark are orphan tokens; rule-strong-dark collides with weight-untrusted-dark
- **Source:** Rubric §2 Token completeness (low)
- **Location:** DESIGN.md frontmatter 35–36; 239
- **Issue:** Defined but never referenced by any `{token}` and never storied. `rule-strong-dark` (`#3D444D`) == `weight-untrusted-dark` (`#3D444D`), so the low-weight epistemic segment reads as a border in dark.
- **Fix:** reference `rule-strong` (the tables imply a 1.5px rule) or drop it; split the dark collision.

### Intentional-looking hex collisions are undocumented in the decision log
- **Source:** Rubric §2 Token completeness (low)
- **Location:** DESIGN.md frontmatter / decision log
- **Issue:** `conflict` `#9B4A2F` == `code-kw` `#9B4A2F` (every light code keyword wears the hard-conflict hue), `ink-dark` == `doc-ink-dark` `#C9D1D9`, `code-type-dark` == `code-num-dark` `#79C0FF`. The log discloses only the conflict-reuses-brick derivation.
- **Fix:** note these as accepted in the decision log or split them, since "every non-neutral hue means something" is the stated thesis.

### button-primary and epistemic-badge sit outside the Component Patterns table
- **Source:** Rubric §3 Component coverage (low)
- **Location:** DESIGN Components; EXPERIENCE Component Patterns
- **Issue:** `button-primary` has a DESIGN row but no EXPERIENCE Component Patterns row (commit/optimistic behavior only implied via `⌘↵`); `epistemic-badge` is specified in Epistemic & Trust Patterns, not the Component Patterns table proper.
- **Fix:** add brief behavioral rows or accept the cross-section placement explicitly.

### Dashboard session row and cost-ledger chip have no anatomy in either spine
- **Source:** Rubric §3 Component coverage (low)
- **Location:** IA/State lines 24, 28
- **Fix:** add a session-row component (progress, ratified count, cost, awaiting-you) and a cost-fact treatment.

### Visual references are global (one IA link), not per-section / per-state
- **Source:** Rubric §5 Visual reference coverage (low)
- **Location:** EXPERIENCE IA; State Patterns
- **Fix:** link the relevant direction file from the silence/fragile/lazy-passed State rows.

### direction-technical.html is an unlinked, unmentioned orphan
- **Source:** Rubric §5 Visual reference coverage (low)
- **Location:** `.working/direction-technical.html`
- **Fix:** optional one-line note in the decision log that it is retained as rejected exploration only.

### Consensus Rail / silence concepts restated across five places
- **Source:** Rubric §6 Bloat & overspecification (low)
- **Location:** DESIGN 245–247, 283; EXPERIENCE 68, 82–84, 122–127, 148–156
- **Issue:** Each restatement adds a facet (acceptable) but it is the one tightenable area.
- **Fix:** let the dedicated section own the concept and reduce the others to a back-reference.

### Component Patterns row labels differ from frontmatter component names (no change required)
- **Source:** Rubric §7 Inheritance discipline (low)
- **Location:** EXPERIENCE Component Patterns vs DESIGN frontmatter
- **Issue:** "Comment thread"/"Vote budget"/"Lens toggle" vs `comment-card`/`vote-token`/`lens-toggle` — each row carries the bridging `{components.*}` ref, so resolution is unambiguous. Same pattern the reference examples use; noted for the cross-ref auditor.
- **Fix:** none required.

### ui-label 10.5px uppercase +0.9px tracked is a legibility risk
- **Source:** Accessibility (low)
- **Location:** `{typography.ui-label}`
- **Issue:** Small + all-caps + letter-spacing degrades reading for low-vision and dyslexic users — and it carries the (already failing) epistemic badges.
- **Fix:** raise to ≥12px or drop uppercase for badge tiers; reserve the 10.5px caps treatment for non-load-bearing kickers.

### Touch-target minimum (44×44px, WCAG 2.5.5) unspecified
- **Source:** Accessibility (low)
- **Location:** §Responsive & Platform; vote-token / status dots / rail segments on mobile sheets
- **Fix:** set a 44px min interactive target on touch breakpoints regardless of visual size.

### Variant causal attribution is softer than proposals'
- **Source:** Trust/Epistemic (low)
- **Location:** EXPERIENCE Component Patterns; DESIGN proposal-card
- **Issue:** Proposals make grounding+causal-chain mandatory anatomy; variant cards are "grounded and tagged to its conflict" but the originating-member/comment causal line isn't called mandatory.
- **Fix:** state explicitly that variants share the same mandatory grounding+causal anatomy.

### Ignored-warning record has no visual
- **Source:** Trust/Epistemic (low)
- **Location:** EXPERIENCE FR-22; DESIGN (none)
- **Issue:** FR-22 commits to recording an ignored flag "visibly," but DESIGN defines no component/token for how it renders on the proposal or in the DAG.
- **Fix:** specify the ignored-warning marker treatment.

### Inline applied-change tier placement unspecified
- **Source:** Trust/Epistemic (low)
- **Location:** EXPERIENCE (body changes "fold in with tier"); DESIGN (none)
- **Issue:** No spec for how the tier shows inside the 64ch reading column without "out-shouting the prose."
- **Fix:** specify a margin/quiet inline tier affordance for the document body.

### Notification entries don't carry the referenced item's tier
- **Source:** Trust/Epistemic (low)
- **Location:** EXPERIENCE Notifications
- **Issue:** A "new proposal awaiting you" notification isn't specified to show the proposal is machine-asserted.
- **Fix:** echo the item tier in the notification row.

---

## Mechanical notes

- **Sources:** all resolve — `prds/prd-IdeaPot-2026-06-20/prd.md`, `architecture.md`, `briefs/brief-IdeaPot-2026-06-20/brief.md` (+ `addendum.md`).
- **Token resolution:** 100% — every body `{token}` in DESIGN.md and every `{...}` in EXPERIENCE.md resolves. Only unused-definition orphans: `rule-strong` / `rule-strong-dark`.
- **Hex collisions (byte-identical across distinct names):** `presence-dark`=`pending-dark` `#BC8CFF` (rule-violating); `rule-strong-dark`=`weight-untrusted-dark` `#3D444D`; `conflict`=`code-kw` `#9B4A2F`; `ink-dark`=`doc-ink-dark` `#C9D1D9`; `code-type-dark`=`code-num-dark` `#79C0FF`.
- **Name consistency:** Component Patterns row names are behavioral groupings, not 1:1 token names, but all bridge via `{components.*}` — no broken cross-refs.
- **Mermaid:** none present as fenced blocks; Key Flows are prose-numbered (matches reference convention).
- **Frontmatter:** both files carry `name`/`status`/`created`/`updated`/`sources`; DESIGN adds `description`. Both `status: draft`.
- **Broken cross-refs:** none. One soft dangling deferral: EXPERIENCE→DESIGN for contrast targets DESIGN does not provide.
- **Dedup:** severity counts are deduped across the three reviewers; 5 findings were raised independently by 2+ reviewers. `presence-dark`==`pending-dark` is the only triple-convergence.
