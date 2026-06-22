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
| Dashboard / Session list | App open / `g h` | Home. All sessions, each with section progress, ratified count, cost fact, "awaiting you" state, and a `⏸ Paused` marker when convergence automation is clock-frozen. Convergence is opt-in, never forced. |
| Session workspace | Session row / `Enter` | Container for the 3 views + global chrome. Default view = Document. |
| · Document editor | Workspace default / `g e` | The artifact as a typeset document (FR-1). Select span → comment; multi-cursor presence; applied changes fold in with epistemic tier. The hero plane. |
| · Convergence panel | Right dock / `v` | Open Round, included `clarified` comments, Change Proposal + Variant cards, dual consensus bar, vote budget, mediation panel, DAG mini-map (FR-7..16). |
| · Provenance DAG canvas | Mini-map `↗` / `g d` | First-class third view. Lucidchart-grade decision-archaeology graph with pan/zoom/time-scrub (FR-20/21). |
| · Input & Generation | Composer `@ai` / `/draft` | Two authoring paths: direct edit, and **comment-as-prompt** — `@ai`/`/draft` flips the composer to a generate request that populates the target region; the result carries a hueless provenance pill traceable to the prompt-comment + DAG node. Gated by region maturity. See § Input & Generation. |
| · Presence & Co-presence | Document / global chrome | Two orthogonal channels — WHO (identity-hue on avatar/cursor/chip) ⟂ WHAT (status glyph + label). v1 is region-level presence (live pixel cursor → v1.1). See § Presence & Co-presence. |
| · Conflict & Reconciliation | Concurrent edit to a region | Optimistic concurrency; a rejected concurrent edit is **never silently lost** — a non-blocking reconciliation card (my version / their version / merge). See § Conflict & Reconciliation. |
| · Ratification | Settled region / rail | The explicit, user-triggered convergence climax — "we agreed, lock it in"; quiet convergence *invites* ratification rather than auto-flipping. See § Region Maturity & Ratification. |
| Notifications inbox | Top bar `3 awaiting you` / `g i` | Per-member "items awaiting *your* response"; delivered/seen Delivery Receipt distinct from online presence (FR-33), surfaced as two separate columns. Hosts the "While You Slept" recap — see `mockups/while-you-slept.html`. |
| Session Control & Config | Gear `⚙` / `g ,` | Per-session control surface: **convergence rules** (threshold, lazy-consensus window, vote budget — edits apply next Round), **convergence-automation pause/resume** (clock-freeze), **Inputs & Sources** management, and **cost/model** visibility (FR-35/36/37; FR-15/16/18/27/28; D6/D33/D36/D37). Rule edits recorded as DAG amendments. An operations console, not a governance console — see § Session Control & Config. |
| Onboarding / Setup & Health | First launch / `g s` | One-off operator wizard — instance basics · LLM providers + non-billable checks · git auth/PAT · read-only host mounts · MCP/skills registry — re-runnable as a live Setup & Health view (FR-38–42; D38–D41). **Infrastructure-only — confers no governance authority** (D33.f); secrets → Secret Store, never the DAG. See § Onboarding & Setup. |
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
| "Auto-convergence paused — nothing will lazy-pass until you resume" | "Paused" / "Convergence stopped" |
| "Applies next round — this round is locked" | "Settings saved" |
| "$2.41 this session · 18 calls" | "Estimated cost" |
| "Access inherited from source" | "Set permissions" |
| "Stored in the secret store · never shown again" | "Your key: sk-abc…" / echoing a stored secret |
| "✓ reachable · checked 12:04" / "✗ couldn't reach — check the key" | "Connected!" / bare "Error 401" |
| "Registered · available for later" | "Active" / "Enabled" for an unused MCP server or skill |
| "Read-only · /team/docs" | "Full disk access" |
| "Setup doesn't make you an admin — the team governs the rules" | "You are the owner/admin" |
| Report the epistemic *tier*; state the cost as a fact | Imply truth, certainty, or success the system hasn't earned |
| "Tell the AI what to draft for this section…" (composer placeholder on `@ai`) | "Ask AI anything" |
| "@ai turns this into a draft request — your teammates review the result." | "AI will write this for you" |
| "✦ AI draft · from Mina's prompt" | "AI-generated" / "Verified ✓" |
| "Draft · not yet reviewed by the team" | "AI suggestion" / "Done" |
| "This will be proposed as a change for the team to vote on." | "Saved" (hiding the settled-region proposal route) |
| "A newer version exists — your version / their version / merge" | "Conflict — save failed" / silently overwriting one side |
| "Mina is editing here" / "✦ AI is drafting · from Mina" | "AI is typing…" colored like a person |
| "Last active 2m ago" | A stale cursor drawn as live / present |
| "Looks settled — lock this in?" | Auto-flipping a region to "Ratified ✓" with no one asking |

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
| Prompt card | Document / thread | {components.prompt-card} — the comment-as-prompt request. When a comment opens with `@ai`/`/draft` the {components.comment-card} composer flips to a generate request (placeholder *"Tell the AI what to draft for this section…"*). The request renders distinct from a normal comment and is **never** trust-teal; it produces a generated block carrying the {components.provenance-pill}. Gated by region maturity. See `mockups/generation-presence.html`. |
| Provenance pill | Generated content (doc / panel / DAG) | {components.provenance-pill} — *"✦ AI draft · from {name}'s prompt."* **Hueless, never trust-teal**; the `✦` is decorative (`aria-hidden`), the text is the accessible name. A cross-surface anchor: links to the prompt-comment and the DAG node. The block also wears a `machine-asserted` {components.epistemic-badge}. |
| Presence chip | Document / global chrome | {components.presence-chip} — WHO (identity-hue on the avatar only) ⟂ WHAT (glyph + label). States: `◎` viewing · `✎` active · `✦` AI-generating (hueless) · `☾` away · `◌` stale-gone. Decays by opacity (present → away → stale-gone); the AI-generating chip morphs into the provenance pill on completion. Identity always carries a name in text. See `mockups/generation-presence.html`. |
| Reconciliation card | Document region | Non-blocking optimistic-concurrency resolver. A rejected concurrent edit surfaces *"A newer version exists — your version / their version / merge"*; the member's text is **never silently lost** (FR-2 dignity). A presence soft-lock (*"X is editing here"*) prevents most collisions. Framed as a convergence moment, not an error. See `mockups/generation-presence.html`. |
| Region maturity / Ratify | Document region / rail | {components.region-maturity} — cold/provisional accepts direct edits & AI-generation; settled routes any change to a change-proposal→vote; ratification is the user-triggered lock-in (a calm earned trust-teal `✓ Ratified` seal). Quiet convergence *invites* ratification, never auto-flips. |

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
| Automation paused (clock-freeze) | Top bar / Session Control / session row / inbox | When convergence automation is paused, a calm persistent indicator (`⏸ Paused · resumes 1h 23m`) shows on the workspace chrome and the session row; **lazy-pass and backstop Round-close are suspended**; manual comment/vote/round actions continue. Never an error, never a block; a *held* state, not an alarm (FR-36, D36). |
| Config applies-next-round | Session Control | A rule edit (threshold / window / budget) confirms with **"applies next round — this round is locked,"** not a generic "saved" — the pinned-Round semantics are made honest (FR-15/16/18, D6). The change is visible in the DAG as an amendment. |
| Cost ceiling reached | Top bar / Session Control | When an open Round's projected cost crosses the per-Round ceiling, **automation pauses** and a calm flag explains why; the system **never fabricates a proposal to stay under budget** (FR-35, NFR-5, D28). |
| Health check | Onboarding / Setup & Health | Each probe reports an honest **`✓ reachable` / `✗ unreachable` / `○ skipped`** (icon-led, never color-only); checks are **non-billable** and re-runnable; a failure explains the fix, never blocks (FR-39, D39). |
| Secret set (write-only) | Onboarding | A stored credential shows only *"set · stored in the secret store"* with a replace affordance — it **never echoes the value**; secrets never reach the projection or DAG (FR-39/40, D14/D24). |
| Registered, not active | Onboarding / agents | A registered MCP server or skill reads as **"available for later,"** not "on" — Agent invocation is a deferred seam; the UI never implies a capability is in use when it isn't (FR-42, D41). |
| Awaiting you | Dashboard / inbox / rail | `◷` + count in `{colors.pending}` (now blue, off the presence axis); tied to a **confirmed Delivery Receipt**, distinct from online presence (FR-33, D9). |
| Connection loss (WebSocket drop) | Top bar banner / workspace | The browser renders projection deltas over WebSocket (D5/D25); a dropped socket shows a calm **"Reconnecting — showing last synced state"** banner and marks the view **read-only until resync** (no local domain compute, no fabricated deltas). On reconnect it replays from the ledger and clears the banner. Never a silent stale view, never a hard error. |
| Permission-denied / ACL-hidden | Document / panel / thread | Content outside a member's ACL (FR-26) is **simply absent** — not rendered as a blocked/locked screen that advertises hidden material. No "you don't have access" wall; the surface composes from only what the projection authorizes. Direct navigation to an unauthorized item resolves to the honest empty/not-found state, never a teaser. |
| Focus (keyboard) | Every interactive surface | Any focus-visible element renders the `{colors.focus-ring}` 2px outline + 2px offset (DESIGN.md → Components, Focus state). Focus moves in reading order; on view switch (`g d`/`g e`/`g i`) focus lands on the new view's primary heading; overlays trap focus while open and **restore focus to the trigger on close**. |
| Generation (comment-as-prompt) | Document / thread | `@ai`/`/draft` flips the composer to a generate request (the {components.prompt-card}); lifecycle **requested → streaming → produced**. The result is inserted into the target region with the hueless {components.provenance-pill} (`machine-asserted`), traceable to the prompt-comment + DAG node. Announced via an `aria-live` region; focus is managed when the block is replaced (FR-2, NFR-5/6). |
| Presence states | Document / chrome | viewing / active / AI-generating-on-behalf-of-X (hueless `✦`) / away / stale-gone. WHO = identity-hue on the avatar only; WHAT = glyph + label + motion (no identity-hue). Region-level in v1 (pixel cursor → v1.1). |
| Conflict / reconciliation | Document region | Optimistic concurrency: a concurrent edit may be rejected, but the member's text is **never silently lost** — a non-blocking reconciliation card ("a newer version exists · my version / their version / merge"). A presence soft-lock prevents most collisions. A convergence moment, not an error (D7/NFR-2 underneath). |
| Region maturity (cold / settled) | Document region | Cold/provisional accepts direct edits & AI-generation; a **settled** region routes any change to a change-proposal→vote — *"This will be proposed as a change for the team to vote on."* |
| Ratification | Document region / rail | Explicit, user-triggered lock-in — *"we agreed, lock it in."* Quiet convergence **invites** ratification (*"Looks settled — lock this in?"*) rather than auto-flipping; the ratified region carries a calm earned trust-teal `✓ Ratified` seal (color never the only cue). Recorded in the DAG. |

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
- **Session control states are non-color, keyboard-reachable, and announced.** The automation-paused state carries `⏸` + the words "Paused · resumes …" (never hue alone); the config "applies next round" confirmation and the cost-ceiling pause are conveyed in text. The whole Session Control surface is operable from `g ,` / the command palette, and the automation-pause and cost-ceiling-pause transitions announce via an `aria-live="polite"` region.
- **Onboarding is keyboard-complete and honestly labeled.** The wizard / Setup & Health is reachable via `g s` / the palette; secret fields are properly labeled **write-only** inputs (the value is never rendered, not even a masked echo of a stored secret); health status is conveyed by **icon + text** (`✓`/`✗`/`○`), never color alone; check transitions announce via `aria-live="polite"`.
- DAG canvas carries an accessible text alternative (the decision-archaeology trail as a navigable list), **each entry stating its epistemic tier in text**, so provenance and tier are not vision-gated.
- **AI-generated content is announced and focus-managed.** Inserted generation announces via an `aria-live` region ("AI draft inserted, from Mina's prompt"); when a block is **replaced** by a produced result, focus moves to the new block (or its provenance pill), never dropped. The {components.provenance-pill}'s `✦` is decorative (`aria-hidden`) and its **accessible name is the text** ("AI draft, from Mina's prompt") — not color- or glyph-gated.
- **Presence announcement floor.** Announce only **capability-changing transitions** — join / leave debounced as `aria-live="polite"`, conflict as `assertive`; cursor movement and viewing changes are **silent** (decorative, D21). **Identity always carries a text label** (the person's name) — never conveyed by color or position alone (extends the Delivery-Receipt-vs-presence rule above).

## Epistemic & Trust Patterns

The differentiator. These patterns are the product's heart, not polish.

- **Epistemic-tier badges everywhere — always-on, lens-independent.** Every surface that shows AI-derived or applied content carries a {components.epistemic-badge} from the enum `{human-verified, actively-approved, lazy-passed, machine-asserted}`: applied changes, proposals/variants, **DAG nodes**, and **the Clarification Agent's in-thread replies** (a model utterance is always `machine-asserted`, never trust-styled). The tier is a **persistent node/item attribute, never gated behind a Convergence Lens** — the Trust lens may *emphasize* tier, it is never the only place tier appears. Only `machine-asserted` is dashed-on-inset; verified/lazy carry solid borders (DESIGN.md → epistemic-badge). The system **may lose certainty, never manufacture it** — it states the tier, never "true" (D2/D8/D16).
- **Source-grounding trace on every proposal.** A Change Proposal shows its grounding refs + originating Comment/Member causal chain ("Grounded in 2 sources" · "Mina's comment caused this"; FR-8). **A proposal that cannot be grounded does not appear** — visible silence (NFR-5).
- **Silence is a feature.** No grounded proposal ⇒ a calm empty state, never an error. The honest copy: "Won't guess — add evidence to unblock."
- **Ignored-warning record.** When a member proceeds past a flag (fragile, deprecated grounding), the act is **recorded visibly** — "the record speaks" — but never blocked (FR-22).
- **Decision archaeology.** Any applied change traces back through comments / variants / evidence / votes — "git blame for decisions" — navigated in the DAG and reachable from the applied paragraph (FR-21).
- **Grounding decay.** Stale or deprecated grounding is surfaced (stale certainty = fabricated certainty, D10); proposals depending on a deprecated resource are flagged until a replacement is agreed (FR-29). Promote a comment's info → a grounding trace (FR-30).
- **Symmetric evidence standard.** Rank never adds weight; only grounded evidence does. The UI surfaces **blast radius + epistemic debt at the moment of voting/signing**, not only after the fact (FR-6, strategic).

## Input & Generation

Two authoring paths feed the document, and the maturity of the target region decides which is allowed (see § Region Maturity & Ratification).

- **Direct edit.** A member edits prose in the document window. Even a "direct" edit is a **server-authoritative write** (single-writer, D5/D26): *direct* means no change-proposal→vote ceremony, **not** client-side speculative co-editing — the canonical body is never locally optimistic (consistent with State Patterns → Authoritative body and the rejected hyper-reactive anti-pattern).
- **Comment-as-prompt.** When a comment opens with `@ai` or `/draft`, the {components.comment-card} composer flips into a **generation request** (the {components.prompt-card}) — placeholder *"Tell the AI what to draft for this section…"*, with the honest intent hint *"@ai turns this into a draft request — your teammates review the result."* The request targets a region; the AI populates it through a visible lifecycle — **requested → streaming → produced**.
- **The result is honest and traceable.** Generated content carries the hueless {components.provenance-pill} *"✦ AI draft · from {name}'s prompt"* (never trust-teal) and a `machine-asserted` {components.epistemic-badge}, anchored both to the originating prompt-comment and to its DAG node — a draft is always traceable to who asked for it. Until the team reviews it, it reads *"Draft · not yet reviewed by the team."*
- **Gated by maturity.** Both paths apply directly to a **cold / provisional** region; against a **settled** region they route to a change-proposal→vote instead.

See `mockups/generation-presence.html`.

## Region Maturity & Ratification

Every region carries a binary, user-visible **maturity** — and ratification is the convergence climax the product sells.

- **Cold / provisional.** The default. Edits and AI-generation apply directly (still server-authoritative; see § Input & Generation). The region reads as plain reading surface.
- **Settled.** Once a region has converged it reads distinct (a calm settled treatment, {components.region-maturity}) and **routes any further change to a change-proposal→vote** — *"This will be proposed as a change for the team to vote on."* — so a settled agreement is never quietly overwritten.
- **Ratification is explicit, visible, and user-triggered** — *"we agreed — lock it in."* It is the one place trust-teal is genuinely earned (team-ratified consensus), shown as a **calm** `✓ Ratified` seal, never a celebratory flash, and recorded in the DAG.
- **Invite, don't auto-flip.** When convergence happens quietly, the system **invites** ratification with a gentle *"Looks settled — lock this in?"* rather than silently flipping a region to ratified. Convergence is a human act; the engine surfaces it, the team confirms it.

See `mockups/generation-presence.html`.

## Real-time & Async Patterns

The teams are timezone-distributed; members are routinely **asleep while others converge**. Async dignity is a first-class concern.

- **Presence ≠ delivery receipt.** Live cursors, typing, and online dots are **ephemeral, outside the ledger, zero judgment weight** (D21) — decorative. A **Delivery Receipt** (delivered/seen) is a distinct, ledgered fact that gates lazy consensus (FR-33, D9). The UI never conflates "online" with "saw it."
- **Lazy consensus never auto-passes on wall-clock alone.** It requires a **confirmed Delivery Receipt + positive quorum**; the 2h window is a *backstop*, not the trigger (FR-18, D9). Outcomes read honestly: "Passed without objection · delivered 03:14," never "approved."
- **"While You Slept" recap.** On return, the inbox leads with a recap grouped into three honest buckets — **what your input became** (proposals carrying your name on the causal chain), **what was decided while you were away** (passed without objection, or *held* when delivery could not be confirmed), and **what now awaits you** — restoring context without a meeting (drives UJ-1/UJ-3). See `mockups/while-you-slept.html`.
- **Timezone-aware presence.** Chrome shows collaborators' local state ("Mina asleep · 02:14 KST") so async expectations are set honestly, not as "unresponsive."

## Presence & Co-presence

Co-presence runs on **two orthogonal channels** so the product never confuses *who* with *what*.

- **WHO = identity.** A person is an avatar + monogram + name, tinted with one `{colors.identity-hue-1}`…`{colors.identity-hue-6}`. Identity-hue lives **only on the avatar / cursor / presence-chip — never on content or a region** (content/region color is owned by maturity/trust), and is **never shown alone** (always with the monogram + name).
- **WHAT = status.** Carried by a non-color glyph + label + motion, never by identity-hue. v1 states: **viewing** (`◎`) · **active** (`✎`, human edit or draft) · **AI-generating-on-behalf-of-X** (a hueless `✦` shimmer; identity-hue appears only on a small attribution avatar; the generating chip morphs into the result {components.provenance-pill}) · **away** (`☾`) · **stale-gone** (`◌`).
- **AI is not a teammate.** The AI-generating state is **hueless** — never a person's color, never trust-teal — because model output is `machine-asserted`, not earned trust.
- **v1 is region-level presence.** "X is here / editing here" resolves to a region, not a pixel; live pixel-level cursors are deferred to v1.1.

See `mockups/generation-presence.html`.

## Conflict & Reconciliation

Concurrency is **optimistic**, and the floor is dignity: a member's text is **never silently lost**.

- **Soft-lock first.** A presence soft-lock — *"Mina is editing here"* — prevents most collisions before they happen.
- **Reconcile, don't fail.** When a concurrent edit to the same region is rejected, the UI shows a **non-blocking reconciliation card** — *"A newer version exists — your version / their version / merge"* — never a destructive overwrite and never a dead "save failed" error. The member chooses.
- **Framing.** A conflict is a **small convergence moment**, not an error state — surfaced calm and warm (DESIGN.md → conflict is warm-brick, never clinical alarm-red).

See `mockups/generation-presence.html`.

## Presence honesty & decay

Presence is **heartbeat-confident and honest about its own staleness** — stale certainty is fabricated certainty (D10), and presence is no exception.

- **Confidence ramp.** A heartbeat moves a member through **present** (≲10s) → **away** (30–60s, or tab hidden) → **gone** (>~2min), fading the {components.presence-chip} through its decay ramp.
- **Never stale-as-fresh.** A decayed presence renders as a faded, `◌`-marked *"Last active 2m ago"* chip — **never** as a solid, present cursor (consistent with timezone-aware presence, *"Mina asleep · 02:14 KST"*).
- **Zero judgment weight.** Presence stays ephemeral, outside the ledger, and carries no consensus weight (D21) — distinct from the ledgered Delivery Receipt that gates lazy consensus (FR-33).

See `mockups/generation-presence.html`.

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

## Session Control & Config

The per-session operations surface (`⚙` / `g ,`). Calm and honest like everything else — a session is **configured and steered here, never governed** here. The view is keyboard-complete and groups four concerns; it is deliberately **not** a governance console (constitution amendment history, section reopen, and relevance/weighting live in the DAG and section headers, not here). See `mockups/session-control.html` (light register, shown in the paused / clock-frozen state).

- **Convergence rules.** The Session Config knobs — consensus threshold (default 75%), Vote Budget (default 5), Lazy-Consensus backstop window (default 12h) — edited inline with {components.config-control}. Each control states honestly that a change **"applies next round — this round is locked"** (the open Round is pinned at `RoundOpened`; FR-15/16/18, D6). Edits are recorded as **DAG amendments** — the rules are versioned data, not buried settings (D33). The window control restates its own role: the 12h window is a **backstop**, not the trigger (FR-18) — distinct from the 2h clock-freeze pause below (FR-36).
- **Convergence automation (pause / resume — clock-freeze).** One honest {components.automation-toggle}. Paused copy: **"Auto-convergence paused — nothing will lazy-pass until you resume"** with a `⏸ resumes in 1h 23m` countdown (default 2h freeze; resume earlier or extend). While paused, **lazy-consensus timers and backstop Round-close are suspended; manual comment / vote / round actions continue** (FR-36). The pause is a **recorded fact** — it appears in the DAG and in the "While You Slept" recap as *"held — automation paused by Daniel,"* never as a silent stall. The load-bearing guarantee, surfaced in the control itself: **a frozen window never lets silence become approval** (FR-18/36, D36).
- **Inputs & Sources.** The session's **Artifact + version history** (re-import creates a new version, never a silent overwrite; FR-1) and the **context-acquisition source set** — the git repos / URLs / bash capabilities the Local Daemon may read (FR-27). Each source shows its **inherited ACL read-only** — *"access inherited from source"* — because IdeaPot never redefines access (FR-26). Adding or removing a source is a recorded change; an empty source set is a calm state, not an error. A source the daemon could not be permitted to read (outside the capability manifest) is shown disabled with an honest reason, never silently accepted (D5/D37).
- **Cost & Models.** The per-session **cost ledger as a fact**, never a guess — *"$2.41 this session · 18 calls"* (FR-28, D28) — and the cheap-acquisition / frontier-digestion tier split shown as information. An **optional per-Round cost ceiling**: when an open Round's projected cost crosses it, **automation pauses and a flag is raised — the system never fabricates a proposal to stay under budget** (FR-35, NFR-5).

## Onboarding & Setup

The one-off operator surface (`g s`, and the first thing a fresh instance shows). A calm guided wizard that **sets up infrastructure and nothing else** — it never makes the operator an admin, and it says so. Re-runnable any time as a live **Setup & Health** view. Honest throughout: secrets are write-only, checks report what they actually found, and a registered-but-unused capability reads as *available*, not *active*. See `mockups/onboarding-setup.html`.

- **No authority, stated plainly.** The wizard opens by saying setup configures the instance but **does not grant governance power** — the rules are team-converged, not operator-set (D33.f). There is no "admin" badge to earn here.
- **Instance basics.** Identity / OIDC, database, signing-key custody — surfaced for completeness; in a self-host deploy these are mostly confirmed, not authored.
- **LLM providers + checks.** Add providers, paste API keys into a **write-only secret field** (*"stored in the secret store · never shown again · never in the record"*), assign cheap/frontier tiers. Each provider runs a **non-billable connectivity check** with an honest result: `✓ reachable · checked 12:04` / `✗ couldn't reach — check the key` / `○ skipped`. A failed provider degrades gracefully — it never fabricates (NFR-5).
- **Acquisition credentials (git / PAT).** Configure the git auth / PAT the Local Daemon uses to read repos — write-only, stored in the Secret Store. An auth check reports reachable / unreachable / skipped. Credentials enable acquisition; they **do not widen anyone's access** (access stays source-inherited, FR-26).
- **Host volume mounts (read-only).** Grant the daemon **read-only** access to local doc paths — *"read-only · /team/docs"*. Each mount is an explicit allowlist entry, fail-closed, later selectable into a session's Inputs & Sources (FR-37). The UI makes read-only and the path boundary visible; a path outside the allowlist simply cannot be read.
- **MCP servers & skills.** Register MCP servers and skills the application makes available to Agents. v1 **registers and surfaces availability** — each reads honestly as *"registered · available for later,"* not active, because Agent invocation is a deferred seam. Any server credentials are write-only secrets.
- **Health summary (re-runnable).** The final step — and the standalone Setup & Health view — is a live checklist of every probe (providers, git, mounts, MCP) with reachable / unreachable / skipped, re-runnable on demand. Honest, never a fake green.

Distinct from the deferred member-facing onboarding *tutor* (PRD §6.2): this is the operator's setup, not a member's first-use walkthrough.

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
- **Rejected — a unanimity gate that paralyzes:** decisions ratify by **consent, not score** — one person, one voice; a section locks when no one files a **reasoned objection** (FR-45, UX-DR27), with carry-over for unresolved items (FR-19). The **weighted % is a signal, not a gate** — a displayed read on how *fragile* the agreement is (FR-16, UX-DR6), never a pass/fail line. Disagreement is safe *and* heard — an objection pauses the lock, it doesn't lose a vote.
- **Rejected — forcing all signal to be quantitative:** votes and weights coexist with **grounded prose, comments, and evidence**; the dual bar deliberately shows where a number hides thin agreement.

## Key Flows

### Flow 1 — Daniel runs a round (UJ-1, tech lead, 5-person team across two time zones)

1. **Daniel** imports a BMAD output as an **Artifact** into a new session (FR-1); it lands as a typeset document with stable span anchors.
2. Overnight, teammates leave **Comments asynchronously** on spans (FR-2/3); ambiguous ones badge `clarifying`, and the **Async Clarification Loop** resolves them (FR-4/5).
3. In the morning Daniel **Opens a Convergence Round** (FR-7); the **Synthesizer** posts source-grounded **Change Proposals** plus **Variants** where comments conflict (FR-8/10/11) — each card showing "Grounded in N sources" and its causal chain.
4. The team **votes** from their budgets (FR-13/15); agreed changes fold into the body with their epistemic tier; disputes **carry over** to the next round (FR-19).
5. **Climax:** the Artifact reaches **Ratified** by consent — each section locks once it draws **no standing objection** (FR-45); beside each, the **dual bar shows naive vs. weighted agreement** (UX-DR6) as an honest fragility read (FR-16/32) — a thin or split bar means "settled, but lightly," informative, never blocking — and **Daniel never scheduled a meeting.** The next round handles only carried-over disputes.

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

### Flow 4 — Daniel freezes the clock so Mina isn't lazy-passed (convergence automation; UJ-3 adjacent)

1. It's late for **Daniel**; a Round is open with two proposals **awaiting Mina**, who is asleep in another time zone.
2. The backstop window would elapse in ~40 minutes — risking a lazy-pass **before Mina's confirmed Delivery Receipt**. Daniel opens **Session Control** (`g ,`).
3. He **pauses convergence automation** (clock-freeze); the chrome shows *"Auto-convergence paused — nothing will lazy-pass until you resume · resumes in 2h,"* and the pause is **recorded in the DAG** with his name (FR-36).
4. The Opportunity-Exhaustion window **stops elapsing**; manual votes still land. Mina wakes, her **Delivery Receipt confirms**, she spends her budget and votes.
5. **Climax:** **nothing passed behind Mina's back** — silence never became approval because the clock was *honestly frozen, not faked*, and the record shows exactly who paused it and why (FR-36, D36). Daniel resumes; the Round closes on real signal.

### Flow 5 — Sam sets up the instance, and gains no power by doing so (operator onboarding)

1. **Sam** (devops) deploys IdeaPot for the team and opens the **Onboarding** wizard on first launch.
2. The wizard states up front that setup configures infrastructure but **does not grant governance authority** (D33.f). Sam adds two LLM providers — keys go to the **Secret Store**, never echoed — assigns cheap/frontier tiers, and runs the **non-billable** checks: `✓ reachable`.
3. Sam sets a **git PAT** for the daemon's repo acquisition and mounts `/team/docs` **read-only**; both pass their checks. Sam registers an MCP server — it reads *"available for later."*
4. The **Health summary** is green-by-honest-probe; the instance is ready, and Daniel can now import an Artifact (Flow 1).
5. **Climax:** the instance is live and auditable — **and Sam holds no special vote, no admin override, no power over any decision.** Setup gave Sam plumbing, not authority; the team still governs the rules. Re-running Setup & Health later re-checks every probe.

### Flow 6 — Mina and Raj converge a section, then lock it in (co-presence → generation → conflict → ratification)

1. **Mina** opens the "Pricing rules" section; the chrome shows **Raj** is here too — his {components.presence-chip} carries his identity-hue **on the avatar only** (`◎ Raj · viewing`). The region is **cold**, so both can author directly.
2. Mina selects the empty span and writes a comment opening with `@ai`: the composer flips into a **{components.prompt-card}** (*"Tell the AI what to draft for this section…"*) and she asks for a first draft grounded in the pricing ADR. Raj watches her chip move `✎ Mina · active` → a **hueless `✦ Mina · AI is drafting`** chip as generation streams (**requested → streaming → produced**).
3. The AI populates the region with a draft carrying the hueless **{components.provenance-pill}** *"✦ AI draft · from Mina's prompt"* (`machine-asserted`, never teal), traceable to her prompt-comment and its DAG node, banner reading *"Draft · not yet reviewed by the team."* Meanwhile Raj had been editing the same paragraph; his save returns a **reconciliation card** — *"A newer version exists — your version / their version / merge."* Nothing Raj typed is lost; the soft-lock had already warned *"Mina is editing here,"* so this is a small convergence moment, not an error. Raj picks **merge**.
4. The section quietly converges; rather than flip it silently, the system **invites ratification** — *"Looks settled — lock this in?"* The team reads the merged, grounded draft and casts the deciding votes.
5. **Climax:** Mina triggers **Ratify** — the calm "lock-in" the product sells. The region settles into its **ratified** treatment with an earned trust-teal `✓ Ratified` seal (the one place teal is genuinely earned), recorded in the DAG. AI *drafted* it, a human conflict *reconciled* it — and the **team**, not the model and not rank, *locked it in*.
