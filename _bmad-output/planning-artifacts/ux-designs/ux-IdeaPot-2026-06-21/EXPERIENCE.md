---
name: IdeaPot
status: final
created: 2026-06-21
updated: 2026-06-21
sources:
  - _bmad-output/planning-artifacts/prds/prd-IdeaPot-2026-06-20/prd.md
  - _bmad-output/planning-artifacts/architecture.md
  - _bmad-output/planning-artifacts/briefs/brief-IdeaPot-2026-06-20/brief.md
---

# IdeaPot — Experience Spine

> The behavioral contract. Visual identity, color, and component anatomy live in `DESIGN.md`; this spine names information architecture, behavior, states, interactions, accessibility, and journeys. Cross-references to DESIGN.md tokens use `{path.to.token}`. The spines win on conflict with any mock or import.

## Foundation

IdeaPot is a **hybrid product**: a **web multiplayer convergence canvas** is the primary, first-class surface; a **light CLI/daemon** (migrate / replay / export, daemon acquisition) is developer-facing support that the architecture owns — this spine covers it only where it touches a user-visible surface. The web app is built on **Leptos 0.8 (Rust full-stack, WASM) with SSR + hydration on Axum**, styled with **Tailwind + DESIGN.md design tokens + hand-built components** (no heavyweight component library — the editorial identity is bespoke). State is **server-authoritative**: the browser renders **projection deltas over WebSocket** (Leptos signals) and never computes domain state locally (D5/D25/D26). **Desktop is the first-class citizen; the surface is responsive-ready for tablet and mobile** because the user journeys are timezone-distributed async teams.

The product's spine is event-sourced and epistemically honest: the document is a **deterministic fold over an append-only fact ledger**, LLM output is treated as **"what the model said, not what is true,"** and **when the system cannot ground a claim, it stays silent** rather than guessing (NFR-5). Those two facts shape almost every state and interaction below.

## Information Architecture

The home is a **Dashboard / Session list** (entry model confirmed: enter a session, never single-session-direct). A session opens into the **3-view workspace** — Document editor (primary plane) · Convergence panel (proposals/variants/votes) · Provenance DAG canvas (first-class third view) — wrapped by the global chrome (presence, cost ledger fact, `Clean ⇄ Work`, lens, notifications).

| Surface | Reached from | Purpose |
|---|---|---|
| Dashboard / Session list | App open / `g h` | Home. All sessions, each with section progress, ratified count, cost fact, "awaiting you" state. Convergence is opt-in, never forced. |
| Session workspace | Session row / `Enter` | Container for the 3 views + global chrome. Default view = Document. |
| · Document editor | Workspace default / `g e` | The artifact as a typeset document (FR-1). Select span → comment; multi-cursor presence; applied changes fold in with epistemic tier. The hero plane. |
| · Convergence panel | Right dock / `v` | Open Round, included `clarified` comments, Change Proposal + Variant cards, dual consensus bar, vote budget, mediation panel, DAG mini-map (FR-7..16). |
| · Provenance DAG canvas | Mini-map `↗` / `g d` | First-class third view. Lucidchart-grade decision-archaeology graph with pan/zoom/time-scrub (FR-20/21). |
| Notifications inbox | Top bar `3 awaiting you` / `g i` | Per-member "items awaiting *your* response"; delivered/seen Delivery Receipt distinct from online presence (FR-33), surfaced as two separate columns. Hosts the "While You Slept" recap — see `mockups/while-you-slept.html`. |
| Session Config / Constitution | Gear `⚙` / `g ,` | Consensus threshold, lazy-consensus window, vote budget; Constitution = first Session Config, changes recorded as DAG amendments (FR-15/16/18, D33). |
| Provenance export | DAG canvas / Config | Export the append-only, hash-chained DAG (FR-31). |
| Orphan tray | Document banner when anchors fail to rebase | Comments whose span anchors could not re-anchor surface here — re-anchor or resolve, **never silently dropped** (D4, FR-2). |
| Command palette | `⌘K` everywhere | Surface, navigate, act — the keyboard center of gravity. |
| CLI / daemon (support) | Terminal | migrate / replay / export / daemon acquisition. Developer-facing; light coverage. |

**Navigation & responsive collapse.** Desktop renders all four columns (rail · document · Consensus Rail · Convergence panel) with the DAG as a toggled third view. On tablet the Convergence panel collapses to an overlay sheet and the Consensus Rail thins; on mobile the workspace is **document-first**, with Convergence, DAG, and the inbox promoted to full-screen sheets from a bottom action bar. Modal/sheet stacks go **one level deep**, never two.

→ Composition reference: `mockups/workspace-editorial.html` (canonical), `mockups/workspace-dark.html` (dark register).

## Voice and Tone

Microcopy is **calm, honest, evidence-first — no hype.** The product sells trust; copy that overclaims sells against it. Aesthetic posture lives in `DESIGN.md`; the canonical honest strings below are contractual.

| Do | Don't |
|---|---|
| "Grounded in 2 sources" | "Verified ✓" / "AI-approved" |
| "Mina's comment caused this" | "Auto-generated proposal" |
| "Fragile: high agreement, low weight" | "Consensus reached 🎉" |
| "Won't guess — add evidence to unblock" | "No results" / "Nothing here yet!" |
| "Passed without objection · delivered 03:14" | "Approved by the team" |
| "3 awaiting you" | "You have 3 notifications" |
| "What the model said, not what is true" | "The AI determined that…" |
| Report the epistemic *tier*; state the cost as a fact | Imply truth, certainty, or success the system hasn't earned |

## Component Patterns

Behavioral specs. Visual anatomy lives in `DESIGN.md.components`.

| Component | Use | Behavioral rules |
|---|---|---|
| Comment thread | Document, thread band | Select a span → `c` opens the composer anchored to it. Comments are **first-class rich-markdown objects** ({components.comment-card}) — prose, diagrams, math, code render in place. Threads are visible to all members (transparency-as-defense, within ACL; FR-2). Ambiguous comments are badged `clarifying` → `clarified` (FR-4); the Clarification Agent replies in-thread, attributed, and the author confirms/declines (FR-5). The agent reply is a **machine utterance**: it renders in neutral `agent-accent` (never trust-teal), wears a non-trust `◇` glyph, and **carries a `machine-asserted` {components.epistemic-badge}** like any other model output — an in-thread AI reply is never styled as earned trust. See `mockups/comment-editor.html`. |
| Proposal / Variant card | Convergence panel | {components.proposal-card} always shows ≥1 grounding trace + causal chain (FR-8). Originating member can **lock intent**; locked = immutable, edit spawns a new proposal (FR-9). Conflicts surface as **Variant cards**, each grounded and tagged to its conflict (FR-10/11). Pairwise variant compare → ranked/selected variant (FR-14). |
| Vote budget | Convergence panel | {components.vote-token} — for/against from a per-Round budget; remaining count always visible, enforced, resets each Round (FR-13/15). Spending is optimistic-safe but reconciles to the ledger. Dual bar shows naive vs weighted with explicit divergence (FR-16). |
| Consensus Rail | Between document & panel | {components.consensus-rail-segment} stack, one per section — the peripheral focus-finder. Markers: `!` conflict, `▲` fragile, `◷` awaiting you. Click a segment → scroll to that section. Mirrors the left-rail per-section %/badge (always-visible state; FR-17). |
| Lens toggle | Top bar / DAG | {components.lens-toggle} — switches the **Convergence Lens** (Trust / Provenance / Activity overlay) across document, panel, and DAG. Non-destructive overlay; never edits content. |
| Orphan tray | Document banner | When a comment's W3C anchor fails to rebase (D4), it moves to the tray with its original quote; member re-anchors or resolves. Never silently dropped (FR-2). |
| Mediation panel | Convergence panel | Fact-grounded mediation for a conflict — surfaces the competing grounded positions side by side, no winner picked by the engine (FR-12). |
| DAG canvas / node | Provenance DAG (third view) | {components.dag-node}s + edges form the decision-archaeology graph (FR-20/21). **Every AI-derived node carries its epistemic tier as an always-on stamp — independent of the active lens** (FR-1 honesty floor; see Epistemic & Trust Patterns). Keyboard-operable: node focus traversal, arrow-pan, `+`/`-` zoom, `f` fit, and a focusable time-scrubber (see Interaction Primitives). Carries the navigable-list text alternative for AT. |

## State Patterns

All loading / empty / error states **render from server projections only** — never computed locally (D5/D26).

| State | Surface | Treatment |
|---|---|---|
| Optimistic comment | Document / thread | Comment creation **may render optimistically**, then reconciles by `command_id` (D26). If reconcile fails, the comment marks as retrying, not lost. |
| Authoritative body | Document | The document body is **never optimistic**. It changes only after a Proposal applies server-side (single-writer). |
| Applying | Document | While a proposal folds server-side, the target span shows a calm **"applying"** state — not a speculative edit, not a spinner-over-content. Resolves to the applied paragraph with its epistemic tier. |
| Silence (by design) | Section / Convergence panel / Dashboard | When no grounded proposal exists, show a calm dashed empty state: **"Won't guess — add evidence to unblock."** This is a *feature*, never a broken/error/loading-forever state (NFR-5). |
| Pseudo-consensus (fragile) | Proposal card / Consensus Rail | High naive, low weighted → **"Fragile: high agreement, low weight"** flag in warm clay/amber; the dual bar shows the divergence (FR-16). |
| Lazy-passed | Applied change / inbox | Honest badge: **"Passed without objection · delivered 03:14 · no reply by 09:00"** in `{colors.caution}`. Never "approved" (D9/D16). |
| Cold load | Workspace | Projection-driven skeletons matching the 3-view layout; resolve on first delta. |
| SSI conflict (transient) | Any write | A Postgres serialization conflict → server re-decides → UI shows a **transient retry**, not data loss (D7/NFR-2). |
| Graceful degradation | Top bar banner | When a model provider is down, a calm banner states the degraded capability; **the system stays silent rather than fabricating proposals** (NFR-5). Reading, comments, and votes continue. |
| Awaiting you | Dashboard / inbox / rail | `◷` + count in `{colors.pending}` (now blue, off the presence axis); tied to a **confirmed Delivery Receipt**, distinct from online presence (FR-33, D9). |
| Connection loss (WebSocket drop) | Top bar banner / workspace | The browser renders projection deltas over WebSocket (D5/D25); a dropped socket shows a calm **"Reconnecting — showing last synced state"** banner and marks the view **read-only until resync** (no local domain compute, no fabricated deltas). On reconnect it replays from the ledger and clears the banner. Never a silent stale view, never a hard error. |
| Permission-denied / ACL-hidden | Document / panel / thread | Content outside a member's ACL (FR-26) is **simply absent** — not rendered as a blocked/locked screen that advertises hidden material. No "you don't have access" wall; the surface composes from only what the projection authorizes. Direct navigation to an unauthorized item resolves to the honest empty/not-found state, never a teaser. |
| Focus (keyboard) | Every interactive surface | Any focus-visible element renders the `{colors.focus-ring}` 2px outline + 2px offset (DESIGN.md → Components, Focus state). Focus moves in reading order; on view switch (`g d`/`g e`/`g i`) focus lands on the new view's primary heading; overlays trap focus while open and **restore focus to the trigger on close**. |

## Interaction Primitives

**Keyboard-first**, grafted onto the warm editorial surface — power-user speed without losing calm. The keyboard surface is complete; the mouse is parity, not a requirement.

- `⌘K` / `Ctrl+K` — **Command palette**: surface, navigate, act (universal).
- `c` — **Comment** on the selected span (select-span-to-comment is the core document gesture).
- `v` — focus the **Convergence panel** / cast a vote; vote-token spend decrements the visible budget.
- `⌘↵` — **Apply** / commit (post comment, apply proposal).
- `g d` — go to **DAG** canvas; `g e` document, `g i` inbox, `g h` home, `g ,` config.
- `j` / `k` — move through the outline; `a` approve, `o` object on the focused proposal.
- **Select-span-to-comment** — drag/shift-select prose → inline `c` affordance → anchored composer.
- **Vote-token spend** — click or `a`/`o`; budget meter updates optimistically, reconciles to ledger; over-budget is prevented, not punished.
- **Lens toggles** — `1` Trust / `2` Provenance / `3` Activity; overlay applies across all three views.
- **DAG pan / zoom / time-scrub — keyboard-complete, not pointer-only.** Pointer/scroll pan+zoom is *parity*, not a requirement. Keyboard: **arrow keys pan** the canvas, **`+`/`-` zoom**, `f` fit, and **`Tab`/arrow node-focus traversal** moves focus node-to-node along edges (each node shows the `{colors.focus-ring}` and announces its tier + label). The **time-scrubber is a native focusable slider** (`role="slider"`) operable by **←/→ to step, Home/End to jump**, with an `aria-valuetext` reading the timestamp at each step; it replays the provenance graph for decision archaeology. Under `prefers-reduced-motion` the replay steps discretely instead of auto-animating. (This is the only rich client-side interactivity; everything else is server-rendered.)

**Banned:** speculative document edits (body is authoritative-only), manufactured-certainty affordances, auto-pass on wall-clock alone, hover-only actions on touch, modal stacks > 1 deep.

## Accessibility Floor

Behavioral floor. Visual **contrast targets are specified in `DESIGN.md` → Colors** (WCAG AA: ≥4.5:1 body and ui-label/badge small text; ≥3:1 large/non-text and the focus ring) and are load-bearing here, not deferred. Posture: **internal-now, regulated-bones** — built to an audit-legible standard from v1.

- **Keyboard-complete.** Every action (comment, vote, lens, navigate views, **DAG pan/zoom/scrub and node traversal**, ratify) is reachable without a mouse. Vim-style nav and the command palette give motor-limited users the same surface as power users. The DAG is **not** pointer-only: arrow-pan, `+`/`-` zoom, node focus traversal, and a focusable time-scrubber slider (←/→ step, Home/End, `aria-valuetext` timestamp) — see Interaction Primitives.
- **Visible focus, always.** Every interactive element shows the `{colors.focus-ring}` **2px outline + 2px offset** when focus-visible — never the near-invisible default browser outline on cream. The ring clears ≥3:1 against every adjacent surface in both registers (`{colors.focus-ring}` / `{colors.focus-ring-dark}`). Focus is a first-class state for this keyboard-first product.
- **Focus order matches reading order** on every surface; `Esc` closes the topmost sheet/popover. Overlays (command palette, dialogs, mobile sheets) **contain focus while open and restore focus to their trigger on close** — the invariant is "no *unintentional* trap," not "never contain." After a view switch (`g d`/`g e`/`g i`) focus lands on the new view's primary heading.
- **Color is never the only signal.** Every epistemic tier and consensus state pairs color with an **icon + text label** (e.g., `machine-asserted` reads as a dashed neutral badge *and* the word; the Consensus Rail pairs segment color with `!`/`▲`/`◷` markers and 1px hairline dividers). Demotion of machine output is by **shape, never by failing contrast** — every tier label is AA-legible.
- **`prefers-reduced-motion` honored.** Dark-mode glow does not pulse, the DAG time-scrub replay steps discretely rather than auto-animating, and non-essential transitions are gated (WCAG 2.3.3). Nothing is communicated by motion alone.
- **ARIA live regions** announce: incoming comments and proposals (`aria-live="polite"`), the "applying" → applied transition, vote-budget changes, silence/degradation states, and — as `assertive` (recoverable failures) — the **orphan-tray banner appearing** and **optimistic-comment/SSI retry**. **Presence** (cursors, online dots) is announced as decorative/ephemeral and explicitly *not* as judgment-bearing (D21).
- **Delivery Receipt vs presence** is conveyed in text for screen readers, never by color/position alone (FR-33).
- DAG canvas carries an accessible text alternative (the decision-archaeology trail as a navigable list), **each entry stating its epistemic tier in text**, so provenance and tier are not vision-gated.

## Epistemic & Trust Patterns

The differentiator. These patterns are the product's heart, not polish.

- **Epistemic-tier badges everywhere — always-on, lens-independent.** Every surface that shows AI-derived or applied content carries a {components.epistemic-badge} from the enum `{human-verified, actively-approved, lazy-passed, machine-asserted}`: applied changes, proposals/variants, **DAG nodes**, and **the Clarification Agent's in-thread replies** (a model utterance is always `machine-asserted`, never trust-styled). The tier is a **persistent node/item attribute, never gated behind a Convergence Lens** — the Trust lens may *emphasize* tier, it is never the only place tier appears. Only `machine-asserted` is dashed-on-inset; verified/lazy carry solid borders (DESIGN.md → epistemic-badge). The system **may lose certainty, never manufacture it** — it states the tier, never "true" (D2/D8/D16).
- **Source-grounding trace on every proposal.** A Change Proposal shows its grounding refs + originating Comment/Member causal chain ("Grounded in 2 sources" · "Mina's comment caused this"; FR-8). **A proposal that cannot be grounded does not appear** — visible silence (NFR-5).
- **Silence is a feature.** No grounded proposal ⇒ a calm empty state, never an error. The honest copy: "Won't guess — add evidence to unblock."
- **Ignored-warning record.** When a member proceeds past a flag (fragile, deprecated grounding), the act is **recorded visibly** — "the record speaks" — but never blocked (FR-22).
- **Decision archaeology.** Any applied change traces back through comments / variants / evidence / votes — "git blame for decisions" — navigated in the DAG and reachable from the applied paragraph (FR-21).
- **Grounding decay.** Stale or deprecated grounding is surfaced (stale certainty = fabricated certainty, D10); proposals depending on a deprecated resource are flagged until a replacement is agreed (FR-29). Promote a comment's info → a grounding trace (FR-30).
- **Symmetric evidence standard.** Rank never adds weight; only grounded evidence does. The UI surfaces **blast radius + epistemic debt at the moment of voting/signing**, not only after the fact (FR-6, strategic).

## Real-time & Async Patterns

The teams are timezone-distributed; members are routinely **asleep while others converge**. Async dignity is a first-class concern.

- **Presence ≠ delivery receipt.** Live cursors, typing, and online dots are **ephemeral, outside the ledger, zero judgment weight** (D21) — decorative. A **Delivery Receipt** (delivered/seen) is a distinct, ledgered fact that gates lazy consensus (FR-33, D9). The UI never conflates "online" with "saw it."
- **Lazy consensus never auto-passes on wall-clock alone.** It requires a **confirmed Delivery Receipt + positive quorum**; the 2h window is a *backstop*, not the trigger (FR-18, D9). Outcomes read honestly: "Passed without objection · delivered 03:14," never "approved."
- **"While You Slept" recap.** On return, the inbox leads with a recap grouped into three honest buckets — **what your input became** (proposals carrying your name on the causal chain), **what was decided while you were away** (passed without objection, or *held* when delivery could not be confirmed), and **what now awaits you** — restoring context without a meeting (drives UJ-1/UJ-3). See `mockups/while-you-slept.html`.
- **Timezone-aware presence.** Chrome shows collaborators' local state ("Mina asleep · 02:14 KST") so async expectations are set honestly, not as "unresponsive."

## Markdown & Diagram Rendering

Flawless rendering is paramount (decision log) and the renderer is **shared across all three surfaces**: document body, proposals/variants, and comments. Consistency of fidelity is the contract.

- **One renderer, three surfaces.** The same Markdown + diagram pipeline drives the artifact body, proposal/variant cards, and {components.comment-card}. A formula or mermaid diagram looks identical wherever it appears.
- **Comments are first-class rich Markdown.** The composer has a Markdown toolbar and **Write / Preview** tabs; mermaid diagrams, KaTeX math, code blocks, tables, and charts render fully **inside comment threads**, not only the artifact. See `mockups/comment-editor.html`.
- **Server-side render, no script execution.** Untrusted comment Markdown/diagrams are **rendered server-side to sanitized HTML + static SVG, then hydrated** (D5 server-authoritative + sanitize/sandbox). No client script exec; the only client interactivity is DAG pan/zoom/time-scrub.
- **Fidelity targets.** Reading-grade serif body within the {spacing.reading-measure} measure; syntax-highlighted code; editorial tables; inline+display math; captioned figures. Set in `{typography.doc-body}` / `{typography.mono}` per `DESIGN.md`.

## Convergence Lenses & Consensus Rail

The on-demand "visualize the discussion" innovation, kept ergonomic.

- **Convergence Lenses.** A non-destructive overlay toggled via {components.lens-toggle} (`1`/`2`/`3`) that **changes emphasis, never whether a tier is shown**: epistemic tier is always visible on DAG nodes and AI content regardless of the active lens (see Epistemic & Trust Patterns). The lens re-tints the document, panel, and DAG by one dimension at a time:
  - **Trust** — *emphasizes* epistemic tier / weighted consensus (the default lens); tier is shown under every lens, this one foregrounds it.
  - **Provenance** — color by grounding strength and causal lineage.
  - **Activity** — color by recency and who-touched-what.
- **Consensus Rail.** A thin peripheral strip of {components.consensus-rail-segment}s, one per section, that lets a reader find unresolved energy **without reading a word** — directly serving the confirmed goal "users understand where to focus to resolve all." Markers escalate to clay/amber for fragile/disputed; `◷` for awaiting-you. It is a focus-finder, not a control surface; clicking jumps to the section.

## Responsive & Platform

Desktop-first; responsive-ready because the teams are distributed.

| Breakpoint | Behavior |
|---|---|
| Desktop (`≥ lg`) | Full 3-view workspace: rail · document · Consensus Rail · Convergence panel, DAG as a toggled third view. |
| Tablet (`md`) | Convergence panel → overlay sheet; Consensus Rail thins; left rail collapses to a launcher. Document stays primary. |
| Mobile (`sm`) | **Document-first.** Convergence panel, DAG canvas, and inbox become full-screen sheets from a bottom action bar. Reading + comment + vote work; heavy DAG navigation is read-optimized. Command palette opens full-screen. |

The product works on phones for read + comment + vote, but the primary surface is desktop/laptop. Panels never compete with the document on a small screen.

## Inspiration & Anti-patterns

- **Lifted from Google Docs / Confluence:** live multi-cursors and select-line-to-comment — the familiarity that lowers entry cost (the explicit design directive).
- **Lifted from Lucidchart:** the canvas as "the epitome of co-working" — the Provenance DAG third view is the discussion-as-map, with time-scrub decision archaeology.
- **Lifted from Linear / Vercel:** keyboard-first ergonomics — `⌘K`, per-action shortcut hints — grafted onto the warm editorial base.
- **Rejected — hyper-reactive living document:** the body is **authoritative-only and applies deliberately**; no speculative real-time co-edit of the artifact (D4/D26). Reactivity lives in comments and presence, not the canonical text.
- **Rejected — an AI delegate that decides for you:** the engine **surfaces** grounded proposals and conflicts; it never picks a winner or ratifies on the team's behalf (FR-12). When it can't ground, it stays silent.
- **Rejected — a unanimity gate that paralyzes:** consensus is **weighted and thresholded** (default 75%, settable), with carry-over for unresolved items (FR-16/19) — disagreement is safe, not blocking.
- **Rejected — forcing all signal to be quantitative:** votes and weights coexist with **grounded prose, comments, and evidence**; the dual bar deliberately shows where a number hides thin agreement.

## Key Flows

### Flow 1 — Daniel runs a round (UJ-1, tech lead, 5-person team across two time zones)

1. **Daniel** imports a BMAD output as an **Artifact** into a new session (FR-1); it lands as a typeset document with stable span anchors.
2. Overnight, teammates leave **Comments asynchronously** on spans (FR-2/3); ambiguous ones badge `clarifying`, and the **Async Clarification Loop** resolves them (FR-4/5).
3. In the morning Daniel **Opens a Convergence Round** (FR-7); the **Synthesizer** posts source-grounded **Change Proposals** plus **Variants** where comments conflict (FR-8/10/11) — each card showing "Grounded in N sources" and its causal chain.
4. The team **votes** from their budgets (FR-13/15); agreed changes fold into the body with their epistemic tier; disputes **carry over** to the next round (FR-19).
5. **Climax:** the Artifact reaches **Ratified** with a **visible Weighted Consensus level per section** (FR-16/32) — and **Daniel never scheduled a meeting.** The next round handles only carried-over disputes.

### Flow 2 — Priya is overruled by evidence, not confronted (UJ-2, senior architect who outranks the team)

1. **Priya** disputes a Proposal **three times with no new evidence** — her usual win-by-repetition.
2. A junior attaches a **benchmark link as Source Grounding** to the opposing position (FR-8/30).
3. **Weighted Consensus** weights the grounded position higher; rank adds nothing (symmetric evidence standard, FR-16).
4. The Proposal is adopted; the dual bar and grounding trace show *why*.
5. **Climax:** the outcome reflects **evidence, not rank** — the **Provenance DAG shows exactly why, with no human confronting Priya directly** (FR-21). Later, if she adds *genuinely new* evidence, the section **reopens as a localized re-divergence**, not a wholesale relitigation (FR-19).

### Flow 3 — Mina's async input lands with her name on it (UJ-3, junior engineer, another time zone, works while the team sleeps)

1. **Mina** comments on three sections **while the team is asleep** (FR-2); her input historically "gets lost."
2. The **Clarification Loop confirms her intent + Blast Radius while she's still online** (FR-5/6), so her clarified comments enter the next batch **with full attribution**.
3. She spends her **Vote Budget** to signal which points she cares about most (FR-15).
4. She logs off; the team converges; lazy consensus waits on her **confirmed Delivery Receipt**, not the wall clock (FR-18/33).
5. **Climax:** Mina **wakes to find her comments became concrete Change Proposals with her name on the causal chain** ("Mina's comment caused this") — surfaced first in her **"While You Slept"** recap. Her contribution is visible, attributed, and weighted on its merits.
