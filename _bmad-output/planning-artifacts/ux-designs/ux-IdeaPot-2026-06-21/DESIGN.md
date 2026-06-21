---
name: IdeaPot
description: A team convergence engine where AI-generated artifacts are read, argued, and ratified. Reading-first editorial identity — the document is the hero, trust machinery recedes to the margins, keyboard-first ergonomics layered on warmth. Light + dark.
status: final
created: 2026-06-21
updated: 2026-06-21
sources:
  - _bmad-output/planning-artifacts/prds/prd-IdeaPot-2026-06-20/prd.md
  - _bmad-output/planning-artifacts/architecture.md
  - _bmad-output/planning-artifacts/briefs/brief-IdeaPot-2026-06-20/brief.md
colors:
  # --- surfaces (warm paper, light → deep slate, dark) ---
  surface-page: '#EDE6D9'
  surface-page-dark: '#05070A'
  surface-base: '#FAF8F3'
  surface-base-dark: '#0D1117'
  surface-raised: '#F3EEE4'
  surface-raised-dark: '#161B22'
  surface-card: '#FAF8F3'
  surface-card-dark: '#1C2128'
  surface-inset: '#ECE4D6'
  surface-inset-dark: '#21262D'
  # --- ink (warm near-black, light → soft off-white, dark) ---
  ink: '#2B2A28'
  ink-dark: '#C9D1D9'
  ink-soft: '#6C6860'
  ink-soft-dark: '#8B949E'
  ink-faint: '#9A938A'
  ink-faint-dark: '#6E7681'
  doc-ink: '#33312D'
  doc-ink-dark: '#C9D1D9'
  # --- rules / borders ---
  rule: '#E4DCCE'
  rule-dark: '#30363D'
  rule-strong: '#D9D0BF'
  rule-strong-dark: '#3D444D'
  # --- semantic / epistemic ---
  trust: '#3F6F66'
  trust-dark: '#3FB950'
  accent: '#B5654A'
  accent-dark: '#58E1FF'
  caution: '#B0822C'
  caution-dark: '#D29922'
  conflict: '#9B4A2F'
  conflict-dark: '#F85149'
  presence: '#7A4FB5'
  presence-dark: '#BC8CFF'
  # --- presence-identity palette (WHO, not WHAT) ---
  # Per-person identity hues for avatar / cursor / presence-chip ONLY — NEVER on
  # content or a region (region color is owned by maturity/trust). EXCLUDES the
  # teal/green band (~160–190°, reserved for earned trust) and greys. Never shown
  # alone — always paired with a monogram + name. identity-hue-1 == presence (the
  # violet anchor); per-person cursors fan out across the rest.
  identity-hue-1: '#7A4FB5'      # violet (== presence anchor)
  identity-hue-1-dark: '#BC8CFF'
  identity-hue-2: '#B5407A'      # rose
  identity-hue-2-dark: '#F08CB8'
  identity-hue-3: '#4258C4'      # indigo
  identity-hue-3-dark: '#9DB0FF'
  identity-hue-4: '#C2611C'      # rust
  identity-hue-4-dark: '#F0A35C'
  identity-hue-5: '#B5364C'      # crimson
  identity-hue-5-dark: '#F0899B'
  identity-hue-6: '#8A5A3C'      # sienna
  identity-hue-6-dark: '#C9926A'
  # pending = "awaiting YOU" (actionable). Moved OFF the violet/presence axis to a
  # blue that is not spent on trust/caution/conflict/accent/presence. (was #8A7DB0 / #BC8CFF)
  pending: '#2F6699'
  pending-dark: '#7AA2F7'
  # focus-ring = keyboard-focus interaction indicator. OFF the semantic axis (like
  # presence): carries no epistemic/consensus meaning, only "this has focus". Clears
  # ≥3:1 against every surface it lands on, in each register.
  focus-ring: '#1A56DB'
  focus-ring-dark: '#4D8DFF'
  weight-untrusted: '#CFC4B0'
  # split from rule-strong-dark (#3D444D) so a low-weight segment never reads as a border
  weight-untrusted-dark: '#4A525E'
  # dual-bar naive (raw-count) segment — a deliberately neutral cool slate grey-blue,
  # low-status against the weighted bar (caution amber). Off the semantic axis (not
  # pending blue, not focus blue); clears ≥3:1 as a graphical bar on its card ground.
  dual-bar-naive: '#6E7E8A'
  dual-bar-naive-dark: '#7E8C9B'
  highlight-wash: '#FBEFC9'
  highlight-wash-dark: '#2C2C19'
  # --- badge-text legibility variants (AA ≥4.5:1 on their badge grounds) ---
  caution-on-badge: '#7E5B0F'
  machine-on-badge: '#565249'
  # --- code syntax (low-contrast warm, light → GitHub-dark register) ---
  code-bg: '#F4EFE6'
  code-bg-dark: '#0A0D12'
  code-kw: '#9B4A2F'
  code-kw-dark: '#FF7B72'
  code-type: '#3F6F66'
  code-type-dark: '#79C0FF'
  code-str: '#7A6A2F'
  code-str-dark: '#A5D6FF'
  code-com: '#9A938A'
  code-com-dark: '#8B949E'
  code-fn: '#6A4FB5'
  code-fn-dark: '#D2A8FF'
  code-num: '#A65C2E'
  code-num-dark: '#79C0FF'
typography:
  display:
    fontFamily: '"Iowan Old Style", "Palatino Linotype", Palatino, Charter, Georgia, "Times New Roman", serif'
    fontSize: 30px
    fontWeight: '600'
    lineHeight: '1.07'
    letterSpacing: -0.2px
  doc-h2:
    fontFamily: '"Iowan Old Style", "Palatino Linotype", Palatino, Charter, Georgia, "Times New Roman", serif'
    fontSize: 22px
    fontWeight: '600'
    lineHeight: '1.2'
  doc-h3:
    fontFamily: '"Iowan Old Style", "Palatino Linotype", Palatino, Charter, Georgia, "Times New Roman", serif'
    fontSize: 18px
    fontWeight: '600'
    lineHeight: '1.3'
  doc-body:
    fontFamily: '"Iowan Old Style", "Palatino Linotype", Palatino, Charter, Georgia, "Times New Roman", serif'
    fontSize: 17px
    fontWeight: '400'
    lineHeight: '1.72'
  ui:
    fontFamily: 'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif'
    fontSize: 13px
    fontWeight: '400'
    lineHeight: '1.45'
  ui-label:
    fontFamily: 'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif'
    fontSize: 12px
    fontWeight: '600'
    lineHeight: '1.4'
    letterSpacing: 0.9px
  ui-meta:
    fontFamily: 'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif'
    fontSize: 12px
    fontWeight: '400'
    lineHeight: '1.3'
  mono:
    fontFamily: 'ui-monospace, "SF Mono", Menlo, Consolas, "Liberation Mono", monospace'
    fontSize: 13px
    fontWeight: '400'
    lineHeight: '1.65'
rounded:
  sm: 4px
  DEFAULT: 7px
  md: 8px
  lg: 10px
  xl: 12px
  full: 9999px
spacing:
  unit: 4px
  '1': 4px
  '2': 8px
  '3': 12px
  '4': 16px
  '5': 20px
  '6': 24px
  '8': 32px
  '10': 40px
  gutter: 16px
  doc-padding: 40px
  panel-padding: 16px
  rail-padding: 14px
  reading-measure: 64ch
components:
  button-primary:
    background: '{colors.trust}'
    background-dark: '{colors.accent-dark}'
    foreground: '#FFFFFF'
    foreground-dark: '{colors.surface-base-dark}'
    radius: '{rounded.md}'
    font: '{typography.ui}'
  comment-card:
    background: '{colors.surface-raised}'
    background-dark: '{colors.surface-raised-dark}'
    border: '{colors.rule}'
    radius: '{rounded.xl}'
    text: '{typography.doc-body}'
    # Clarification Agent is a MACHINE utterance: neutral, never trust-teal.
    agent-accent: '{colors.ink-soft}'
    agent-accent-dark: '{colors.ink-soft-dark}'
  proposal-card:
    background: '{colors.surface-card}'
    background-dark: '{colors.surface-card-dark}'
    border: '{colors.rule}'
    radius: '{rounded.lg}'
    id-color: '{colors.accent}'
    grounded-color: '{colors.trust}'
    causal-color: '{colors.ink-soft}'
  epistemic-badge:
    # Demotion is per-tier and comes from SHAPE: ONLY machine-asserted is
    # dashed-on-inset. verified/lazy carry a SOLID border on a card ground.
    radius: '{rounded.sm}'
    font: '{typography.ui-label}'
    verified:
      color: '{colors.trust}'
      color-dark: '{colors.trust-dark}'
      background: '{colors.surface-card}'
      background-dark: '{colors.surface-card-dark}'
      border-style: 'solid'
      border-color: '{colors.trust}'
      border-color-dark: '{colors.trust-dark}'
    lazy:
      color: '{colors.caution-on-badge}'
      color-dark: '{colors.caution-dark}'
      background: '{colors.surface-card}'
      background-dark: '{colors.surface-card-dark}'
      border-style: 'solid'
      border-color: '{colors.caution}'
      border-color-dark: '{colors.caution-dark}'
    machine:
      color: '{colors.machine-on-badge}'
      color-dark: '{colors.ink-soft-dark}'
      background: '{colors.surface-inset}'
      background-dark: '{colors.surface-inset-dark}'
      border-style: 'dashed'
      border-color: '{colors.rule}'
      border-color-dark: '{colors.rule-dark}'
  vote-token:
    shape: '{rounded.full}'
    available-color: '{colors.trust}'
    spent-color: '{colors.accent}'
    approve-border: '{colors.trust}'
    background: '{colors.surface-raised}'
    font: '{typography.mono}'
    # paired dual bar: naive (raw count) reads neutral cool grey-blue; weighted
    # (trust-weighted mean) reads caution amber so a high-naive/low-weighted gap is visible.
    dual-bar-naive: '{colors.dual-bar-naive}'
    dual-bar-naive-dark: '{colors.dual-bar-naive-dark}'
    dual-bar-weighted: '{colors.caution}'
    dual-bar-weighted-dark: '{colors.caution-dark}'
  consensus-rail-segment:
    width: 6px
    height: 64px
    radius: '{rounded.DEFAULT}'
    good: '{colors.trust}'
    disputed: '{colors.caution}'
    fragile: '{colors.accent}'
    pending: '{colors.pending}'
    untrusted: '{colors.weight-untrusted}'
    untouched: '{colors.surface-inset}'
  lens-toggle:
    background: '{colors.surface-raised}'
    border: '{colors.rule}'
    radius: '{rounded.md}'
    text: '{colors.ink-soft}'
    active-color: '{colors.trust}'
    font: '{typography.ui}'
  dag-node:
    background: '{colors.surface-card}'
    background-dark: '{colors.surface-card-dark}'
    border: '{colors.rule}'
    border-dark: '{colors.rule-dark}'
    radius: '{rounded.md}'
    label-font: '{typography.mono}'
    edge-color: '{colors.ink-faint}'
    edge-color-dark: '{colors.ink-faint-dark}'
    # tier is an ALWAYS-ON node attribute — never gated behind a lens
    tier-stamp: '{components.epistemic-badge}'
    focus-ring: '{colors.focus-ring}'
    focus-ring-dark: '{colors.focus-ring-dark}'
  automation-toggle:
    # convergence-automation pause/resume + paused indicator.
    # PAUSED is a HELD state, not a judgment: NO semantic hue — signaled by icon + label,
    # never by color alone (never trust-teal = "good", never conflict-red = "error").
    background: '{colors.surface-raised}'
    background-dark: '{colors.surface-raised-dark}'
    border: '{colors.rule}'
    border-dark: '{colors.rule-dark}'
    radius: '{rounded.md}'
    paused-label: '{colors.ink-soft}'
    paused-label-dark: '{colors.ink-soft-dark}'
    paused-fill: '{colors.surface-inset}'
    paused-fill-dark: '{colors.surface-inset-dark}'
    icon-paused: '⏸'
    icon-running: '▶'
    countdown-font: '{typography.mono}'
    font: '{typography.ui}'
  config-control:
    # inline editable Session Config knobs (threshold / window / vote budget).
    background: '{colors.surface-card}'
    background-dark: '{colors.surface-card-dark}'
    border: '{colors.rule}'
    border-dark: '{colors.rule-dark}'
    radius: '{rounded.DEFAULT}'
    value-font: '{typography.mono}'
    label: '{typography.ui-label}'
    # "applies next round" helper is LOAD-BEARING → ink-soft, never ink-faint (tertiary/disabled only)
    helper: '{colors.ink-soft}'
    helper-dark: '{colors.ink-soft-dark}'
  setup-stepper:
    # onboarding wizard progress. Step state by WEIGHT, no semantic hue.
    background: '{colors.surface-raised}'
    border: '{colors.rule}'
    radius: '{rounded.md}'
    done: '{colors.ink-soft}'
    current: '{colors.ink}'
    upcoming: '{colors.ink-faint}'
    font: '{typography.ui-label}'
  health-check-row:
    # INFRA status, NOT epistemic trust: reachable is a neutral ✓, NEVER trust-teal.
    background: '{colors.surface-card}'
    border: '{colors.rule}'
    radius: '{rounded.DEFAULT}'
    ok-icon: '✓'
    ok-color: '{colors.ink-soft}'
    fail-icon: '✗'
    fail-color: '{colors.conflict}'
    fail-color-dark: '{colors.conflict-dark}'
    skipped-icon: '○'
    skipped-color: '{colors.ink-faint}'
    meta-font: '{typography.mono}'
  secret-field:
    # WRITE-ONLY: the stored value is NEVER rendered (not even a masked echo).
    background: '{colors.surface-card}'
    border: '{colors.rule-strong}'
    radius: '{rounded.DEFAULT}'
    set-label: '{colors.ink-soft}'
    font: '{typography.ui}'
    value-rendered: 'never'
  prompt-card:
    # comment-as-prompt: when a comment opens with `@ai` or `/draft`, the comment-card
    # composer flips into a generation REQUEST. The request renders visibly distinct
    # from a normal comment (intent, not utterance) — never trust-teal. The RESULT it
    # produces is a generated block carrying the provenance-pill + a machine-asserted badge.
    background: '{colors.surface-card}'
    background-dark: '{colors.surface-card-dark}'
    border: '{colors.rule-strong}'
    border-dark: '{colors.rule-strong-dark}'
    border-style: 'dashed'
    radius: '{rounded.xl}'
    glyph: '✦'
    glyph-color: '{colors.ink-soft}'
    intent-label: '{colors.ink-soft}'
    text: '{typography.doc-body}'
  provenance-pill:
    # `✦ AI draft · from {name}'s prompt`. HUELESS by contract — NEVER trust-teal and
    # NEVER an identity-hue (the model is not a person and has not earned trust).
    # Cross-surface anchor: links to the prompt-comment AND to the DAG node.
    # The `✦` glyph is decorative (aria-hidden); the accessible name is the text.
    background: '{colors.surface-inset}'
    background-dark: '{colors.surface-inset-dark}'
    border: '{colors.rule}'
    border-dark: '{colors.rule-dark}'
    radius: '{rounded.full}'
    label: '{colors.machine-on-badge}'
    label-dark: '{colors.ink-soft-dark}'
    glyph: '✦'
    glyph-decorative: true
    font: '{typography.ui-meta}'
    tint: 'never'              # hueless — never trust-teal, never an identity-hue
  presence-chip:
    # WHO (identity) ⟂ WHAT (status). The ONLY hued element is the avatar/monogram,
    # tinted with one identity-hue-[1..N]; the chip body + glyph + label are hueless.
    # Never identity-hue alone — always avatar + monogram + name.
    background: '{colors.surface-raised}'
    background-dark: '{colors.surface-raised-dark}'
    border: '{colors.rule}'
    border-dark: '{colors.rule-dark}'
    radius: '{rounded.full}'
    avatar-hue: '{colors.identity-hue-1}'   # one of identity-hue-[1..N] — the ONLY hued element
    label: '{colors.ink-soft}'
    label-dark: '{colors.ink-soft-dark}'
    font: '{typography.ui-meta}'
    # status glyph set (non-color; status is NEVER carried by hue):
    glyph-viewing: '◎'
    glyph-active: '✎'         # human edit or draft
    glyph-ai-generating: '✦'  # HUELESS — AI activity is never colored like a person
    glyph-away: '☾'
    glyph-stale-gone: '◌'
    # confidence-decay ramp (heartbeat-driven; never render stale as fresh):
    opacity-present: '1.0'
    opacity-away: '0.6'
    opacity-stale-gone: '0.35'
    stale-treatment: 'dashed border + ◌ + "last active …" text'   # never a solid present chip
  region-maturity:
    # binary, user-visible settle state of a document region.
    # cold/provisional = plain reading surface (edits & AI-generation apply directly).
    # settled = distinct calm treatment + a hueless `◷` "lock this in?" invite.
    # ratified = the convergence climax: a CALM settle treatment with an EARNED trust seal
    # (ratification IS team-earned epistemic trust — the legitimate, rare use of teal).
    cold-label: '{colors.ink-soft}'
    settled-fill: '{colors.surface-raised}'
    settled-fill-dark: '{colors.surface-raised-dark}'
    settled-border: '{colors.rule-strong}'
    settled-border-dark: '{colors.rule-strong-dark}'
    settled-marker: '◷'        # hueless ratify invite
    ratified-seal: '{colors.trust}'
    ratified-seal-dark: '{colors.trust-dark}'
    ratified-marker: '✓'       # always paired with the word "Ratified" — color is never the only cue
    radius: '{rounded.lg}'
    font: '{typography.ui-label}'
---

## Brand & Style

IdeaPot is where a team reads an AI-generated artifact, argues with it, and ratifies it together. The product premise — carried from the brief's design philosophy — is that **trust is the scarce resource**. Everything that could overclaim, manufacture certainty, or let rank beat evidence is the enemy. The visual identity is the first line of that defense: the interface is **calm and never overclaims**, because a UI that shouts undermines the one thing the product is selling.

The style is **Editorial** — reading-first, warm, low-chrome, a *published article* rather than a dashboard. The artifact is treated as a typeset document: a generous serif reading column on warm cream paper, hairline rules, and convergence machinery (proposals, votes, the provenance graph) pushed to the margins so attention stays on the prose. The governing instinct, repeated through every section below: **the document is the hero; chrome recedes.** Trust is *read*, not *sold*.

Onto that warmth we **graft keyboard-first ergonomics** lifted from the technical direction — a command palette (`⌘K`), per-action shortcut hints (`c` comment, `v` vote, `⌘↵` apply, `g d` go to DAG), vim-style outline movement. Editorial does **not** mean slow or mouse-only; it means a power-user speed layer worn lightly over a reading surface, never the cold density of a developer tool.

Two registers ship from one identity. **Light** is the canonical editorial personality — cream paper, warm ink, restraint. **Dark** is the *same* identity re-skinned to a code-editor-adjacent workbench for long, hours-deep sessions: soft off-white on deep slate, syntax-rich rendering, diagrams that glow faintly so structure reads at a glance without harsh contrast. Dark is not a second personality; it is editorial after sundown.

Posture note: v1 launches as an **internal productivity tool** but is built with **regulated/consumer bones** — accessibility floor, trust/provenance legibility, and audit-clarity are core from day one, not deferred polish. The aesthetic must look correct under scrutiny, because the eventual customer's auditors will scrutinize it.

## Colors

The palette is two-temperature: **warm, low-saturation paper-and-ink for the reading surface**, and a **small, disciplined set of semantic hues** that carry the product's entire trust vocabulary. Color is never decorative here — every non-neutral hue *means something* about epistemic state or consensus, and the same hue must never be spent on chrome.

**Surfaces.** `{colors.surface-base}` (`#FAF8F3`) is the warm cream canvas — the paper the document is printed on, chosen to be non-clinical and easy on the eyes through a long read. `{colors.surface-raised}` (`#F3EEE4`) lifts panels and the convergence column; `{colors.surface-inset}` (`#ECE4D6`) recesses the rail, code gutters, and neutral badges; `{colors.surface-page}` (`#EDE6D9`) is the deeper tone *behind* the app frame. In **dark**, this ramp becomes the workbench: `{colors.surface-base-dark}` (`#0D1117`) editor canvas, `{colors.surface-raised-dark}` (`#161B22`) panels, `{colors.surface-card-dark}` (`#1C2128`) cards, `{colors.surface-inset-dark}` (`#21262D`) insets. The light ramp warms *up* toward the reader; the dark ramp deepens *down* toward focus.

**Ink.** `{colors.ink}` (`#2B2A28`) is a warm near-black, never pure `#000` — pure black on cream reads harsh and breaks the editorial calm. `{colors.doc-ink}` (`#33312D`) is the reading-column body color, a hair softer than UI ink so long-form prose sits gently. `{colors.ink-soft}` carries metadata; `{colors.ink-faint}` carries tertiary/disabled. In dark these invert to soft off-whites (`#C9D1D9` → `#8B949E` → `#6E7681`) — again, never pure white.

**The epistemic-tier color language (the heart of the product).** Every applied change and every proposal wears a tier, and the colors are deliberately *not interchangeable*:

- **human-verified / actively-approved → `{colors.trust}`** (teal `#3F6F66` light, green `#3FB950` dark). Teal is *earned* trust — used only where a human reviewed the change against its sources, where consensus is genuinely good, and on the grounded-source marker. It is the most "positive" color in the system and the hardest to earn on screen.
- **lazy-passed → `{colors.caution}`** (amber). A *warm* amber, intentionally not alarming. Lazy-passed means "passed without objection after a confirmed opportunity," and the color says exactly that: noted, honest, slightly provisional — never the green of verification. As **badge text** it uses the darkened `{colors.caution-on-badge}` (`#7E5B0F`) to clear AA on the card ground; the lighter `{colors.caution}` is reserved for its solid border and for larger/flag uses.
- **machine-asserted → neutral `{colors.machine-on-badge}` on `{colors.surface-inset}`, *dashed* border.** This is the single most important color rule in the product: a machine assertion is "what the model said, not what is true" (D2/D8), so it is *demoted by SHAPE* — a **dashed outline + recessed neutral inset fill + a hueless grey-brown label** — never by failing contrast. The demotion is the dashed-on-inset treatment, not a faint color: the label is `{colors.machine-on-badge}` (`#565249`, AA-legible), because **every tier must be readable** even while the machine tier is visibly the lowest. **Only `machine-asserted` is dashed-on-inset; verified/lazy carry SOLID borders on a card ground** (per `epistemic-badge`). A machine-asserted item must never be styled like an approved one, and a non-machine tier must never be rendered dashed.

**The fragile / pseudo-consensus warning → `{colors.accent}`** (clay `#B5654A` light) escalated alongside `{colors.caution}`. When naive agreement is high but trust-weight is low (FR-16), the divergence is flagged in warm clay-and-amber — strong enough to catch the eye, warm enough to read as "look here," not "alarm." **`{colors.conflict}`** (brick `#9B4A2F` light, red `#F85149` dark) is the deepest warning, reserved for hard conflict markers; the light theme keeps even conflict *warm and brick-toned*, never a clinical red, because the system is surfacing disagreement, not erroring.

**The consensus-rail color ramp** runs the full tier vocabulary as stacked segments (see Components): `{colors.trust}` (agreed) → `{colors.caution}` (disputed) → `{colors.weight-untrusted}` (`#CFC4B0`, present but low-weight) → `{colors.trust}` at reduced opacity (partial) → `{colors.pending}` (awaiting *you*) → `{colors.surface-inset}` (untouched). Adjacent segments need not mutually clear 3:1; they are separated by a **1px `{colors.rule}` hairline divider** so segment boundaries are always perceptible (WCAG 1.4.11), and every escalation also carries a marker (`!`/`▲`/`◷`) — color is never the only cue. In dark the ramp gains a faint glow per segment so the rail reads peripherally without demanding attention.

**Presence** uses `{colors.presence}` (violet `#7A4FB5` light, `#BC8CFF` dark) for live cursors — chosen *off* the semantic axis on purpose: presence carries zero judgment weight (D21), so it must never share a hue with consensus or epistemic state. **`{colors.pending}` — "awaiting *your* response" — is an *actionable* state, not presence, so it is now a distinct blue (`#2F6699` light, `#7AA2F7` dark), moved off the violet/presence axis entirely** (it previously collided with presence, byte-identical in dark). Presence (violet) and pending (blue) are hue-distinct in both registers, and pending is always paired with its `◷` marker. **`{colors.focus-ring}`** (`#1A56DB` light, `#4D8DFF` dark) is likewise off the semantic axis — a keyboard-focus interaction cue with no epistemic meaning, distinguished from pending by role and by its 2px offset-outline *shape* (never a fill). The **automation-paused** state goes one step further: it carries *no* hue at all — pausing convergence is a *held* state, not a judgment (not "good," not "error"), so it is signaled by the `⏸` icon + label on a neutral inset (`{colors.ink-soft}` on `{colors.surface-inset}`), never by color. **Health / connectivity status** (Onboarding) follows the same discipline so the trust palette stays pure: a *reachable* check is a **neutral `✓` (`{colors.ink-soft}`), never the earned-trust teal** — service-reachable is infra status, not epistemic trust; *unreachable* is a warm-brick `✗` (`{colors.conflict}`, a real problem the operator must fix); *skipped* is a faint `○` (`{colors.ink-faint}`) — all icon-led and color-redundant. `{colors.highlight-wash}` (`#FBEFC9`) is the soft comment-span highlight.

**Presence-identity vs status (WHO ⟂ WHAT).** Co-presence carries two orthogonal channels, and they must never blur. **WHO** is identity — a per-person hue drawn from `{colors.identity-hue-1}`…`{colors.identity-hue-6}`, a palette that **excludes the teal/green band (~160–190°, reserved for earned trust) and greys**. Identity-hue lives **only on the avatar / cursor / presence-chip — never on content or a region** (region color is owned by maturity/trust), and is **never shown alone**: it always rides with a monogram + name so identity is legible without color. `{colors.identity-hue-1}` *is* `{colors.presence}` (the violet anchor); per-person cursors fan out across the rest. **WHAT** is status — viewing / active / AI-generating / away / stale-gone — carried by a **non-color glyph set + label + motion, never by identity-hue**. The hardest rule here: **AI activity is hueless** — the AI-generating state shimmers a neutral `✦`, never a person's color and never trust-teal, because the model is not a teammate and its output is `machine-asserted`. Presence is also **honest about decay**: a chip fades through a confidence ramp (present → away → stale-gone) and a stale presence is **never drawn as fresh** (see Components → `presence-chip`). **Region maturity** is the one place a settle state may carry teal: a **ratified** region wears a calm `{colors.trust}` `✓ Ratified` seal because ratification *is* team-earned epistemic trust — the legitimate, rare, restrained use of the most-protected color (see Components → `region-maturity`).

**Code syntax** is a low-contrast warm set in light (`code-kw` brick, `code-type` teal, `code-str` olive, `code-fn` violet) so code blocks belong to the page rather than puncturing it; in dark it becomes a standard GitHub-dark / Tokyo-night register for readability over long sessions.

**Contrast targets (WCAG AA — the audit floor).** Load-bearing combinations and their measured ratios (light register on its stated ground; dark passes equivalently): reading body `{colors.doc-ink}` on `{colors.surface-base}` **12.2:1** and UI `{colors.ink}` **13.5:1** (≥4.5 body); `{colors.ink-soft}` metadata on surfaces **5.2:1**, both ≥4.5. Epistemic badges (`{typography.ui-label}` is bold but <18.66px → small text, AA gate **4.5:1**): verified `{colors.trust}` **5.4:1**, lazy `{colors.caution-on-badge}` **5.8:1**, machine `{colors.machine-on-badge}` **6.2:1 on inset** — all ≥4.5; dark verified 6.4:1 / lazy 6.4:1 / machine 5.0:1. `{colors.focus-ring}` clears **≥3:1 against every surface** it lands on (light 4.9–5.8:1; dark 4.8–5.9:1) per WCAG 2.4.11/2.4.13. Non-text: adjacent consensus-rail segments are separated by a 1px hairline divider (≥3:1) rather than relying on mutual hue contrast. Note `{colors.ink-faint}` (`#9A938A`, 2.86:1) is **tertiary/disabled only** and must never carry real content (e.g. figure captions need a darker token); this is a known constraint left to the per-component contrast pass.

**Documented hex collisions.** Beyond the now-resolved presence/pending and rule-strong-dark/weight-untrusted-dark splits, three byte-identical pairs are **intentional and accepted**: `{colors.conflict}` == `code-kw` (`#9B4A2F`) — code keywords deliberately share the warm-brick family; context disambiguates a conflict marker from monospace syntax inside a code card. `ink-dark` == `doc-ink-dark` (`#C9D1D9`) — the light register sets doc-ink a hair softer than UI ink for warm paper; on dark slate that softening does not apply and both converge to one off-white by design. `code-type-dark` == `code-num-dark` (`#79C0FF`) — the standard GitHub-dark register reuses one blue for types and numbers. Two further intentional aliases anchor the identity palette: `{colors.identity-hue-1}` == `{colors.presence}` (`#7A4FB5`) and `identity-hue-1-dark` == `presence-dark` (`#BC8CFF`) — the violet presence anchor *is* the first identity hue by design.

## Typography

Typography is not decoration here — it is the product's central promise. The decision log is explicit: **flawless Markdown rendering is paramount**; "people care about the look of the app." The artifact must read like a typeset publication, so the type system is built around a **document serif** with optimal measure and a quiet sans for chrome.

**The document is set in a system serif stack** — `"Iowan Old Style", "Palatino Linotype", Palatino, Charter, Georgia` — for the published-article hero. The serif appears in the section title (`{typography.display}`, 30px/600), in-document sub-headings (`{typography.doc-h2}`, `{typography.doc-h3}`), the reading column (`{typography.doc-body}`, 17px / line-height 1.72), table cells, comment prose, and proposal titles. **Reading measure is capped at `{spacing.reading-measure}` (64ch)** — the single most important typographic rule for the reading surface; prose never runs edge-to-edge, because line length is what makes long-form legible.

**Chrome is set in `system-ui` sans.** `{typography.ui}` (13px) for controls and labels, `{typography.ui-label}` (12px, bold, uppercase, tracked +0.9px) for rail headers, section kickers, and epistemic-badge tiers, `{typography.ui-meta}` (12px) for metadata rows. The sans is the quiet functionary; it never competes with the serif for the reader's eye. `ui-label` was lifted from 10.5px to 12px because it carries the load-bearing epistemic badges; even at 12px bold it is still WCAG "small text," so the 4.5:1 badge gate above stands.

**`{typography.mono}`** sets code, IDs (`P-12`), token/cost figures, keyboard hints (`kbd`), and the DAG canvas labels.

The flawless-markdown hero spans every rich element, all rendered with the same fidelity:

- **Code blocks** sit in a bordered card with a `{colors.code-bg}` ground and a mono filename/lang header; syntax uses the warm (light) / GitHub-dark (dark) token set; the block is part of the page, not a foreign window.
- **Tables** use a tracked-uppercase sans header over a 1.5px rule, serif body cells, and a mono first column for keys — quiet, scannable, editorial.
- **Math** renders inline and as display blocks (KaTeX-class) — fractions, summation, results — set in serif so a formula reads as part of the sentence, with the result tinted `{colors.trust}`.
- **Diagrams** (mermaid-class) render **inline in the document body** as bordered figures with italic `{colors.ink-faint}` captions; in dark they gain a subtle SVG glow. Crucially, the *same* renderer drives diagrams inside comment threads and proposal cards (see EXPERIENCE → Markdown & Diagram Rendering).

## Layout & Spacing

The hero is the **3-view workspace**, expressed at desktop as a single screen with four columns: a **left outline rail** (~212px), the **document column** (fluid, the hero), a thin **Consensus Rail** (~14px), and a **right Convergence panel** (~332px). This is the doc-primary, linked-canvas model resolved in the decision log: Google-Docs-familiar document editing is the first-class plane; the convergence machinery (proposals/variants/votes) docks to the right; the **Provenance DAG is a first-class third view** reachable from the panel's mini-map (`↗ expand to canvas`) or directly (`g d`).

**The Consensus Rail** is a deliberate piece of layout, not an afterthought: a thin vertical strip of stacked color segments (one per section) sitting between document and panel, with positioned markers for conflict (`!`), fragile (`▲`), and "awaiting you" (`◷`). It is the **peripheral focus-finder** — a reader can tell at a glance, without reading a word, where the unresolved energy is. This directly serves the confirmed UX goal that "users understand where to focus to resolve all."

**The left rail** carries the outline with per-section weighted-consensus % and a status badge (`✓` agreed / `⚠` disputed / `●` new / `◷` awaiting you / `○` untouched), making focus-finding redundant-but-reliable across rail and Consensus Rail.

**Density is a user choice via the `Clean ⇄ Work` toggle.** *Clean* maximizes the reading surface and recedes chrome (the default reading register); *Work* surfaces shortcut hints, denser metadata, and the full convergence apparatus for active convergence rounds.

Spacing follows a 4px base scale. The document column breathes at `{spacing.doc-padding}` (40px) horizontal; panels and rails sit at `{spacing.panel-padding}` / `{spacing.rail-padding}`; the `{spacing.gutter}` (16px) governs card stacks. Generous vertical rhythm in the reading column is intentional — the reader must be able to pause.

**Responsive collapse:** desktop is first-class; on tablet the Convergence panel collapses to an overlay/sheet and the Consensus Rail thins; on mobile the workspace becomes **document-first**, with Convergence and DAG promoted to full-screen sheets reachable from a bottom action bar (detailed in EXPERIENCE → Responsive & Platform).

## Elevation & Depth

Depth is communicated through **tonal layering first, shadow second** — consistent with the editorial calm. In **light**, surfaces separate by warmth (`surface-inset` recesses, `surface-raised` lifts) and 1px `{colors.rule}` hairlines; shadows are reserved for genuine overlays (the browser/app frame, dialogs, the command palette, expanded DAG canvas) and are large-blur, low-opacity, warm-tinted — a soft glow of light on paper, never a hard drop shadow.

In **dark**, depth is carried by the slate ramp (`surface-base-dark` → `surface-raised-dark` → `surface-card-dark`) plus `{colors.rule-dark}` hairlines, with a faint accent-tinted ring on the frame and a **subtle SVG glow** on diagram nodes and consensus-rail segments — the only place IdeaPot uses luminance as a depth cue, and only ever *subtle*. The `open` section in the rail is marked by an inset accent bar, not elevation.

Hard rule: **elevation never implies trust.** A raised card is not a more-trustworthy card. Trust is carried by the epistemic color/badge system alone, never by how "lifted" something looks.

**Motion is restrained and respects `prefers-reduced-motion`.** The dark-mode SVG glow is steady, not pulsing; the DAG time-scrub replay animates only by user intent. When reduced motion is requested, glow pulsing and replay auto-animation are disabled (the scrubber steps discretely instead) and non-essential transitions are gated (WCAG 2.3.3). Motion is never load-bearing — nothing is communicated by animation alone.

## Shapes

The shape language is **soft, not pill-y** — rounded enough to read as warm paper objects, never so round it tips into consumer-app bubbliness. `{rounded.sm}` (4px) for inline code, tags, and badges; `{rounded.DEFAULT}` (7px) for buttons, inputs, and vote controls; `{rounded.md}` (8px) for toggles, the lens control, and panels; `{rounded.lg}` (10px) for cards, code blocks, and figures; `{rounded.xl}` (12px) for the app frame, dialogs, and the comment composer. `{rounded.full}` is reserved for avatars, status dots, and **vote tokens** (which are literally spendable round tokens). Imagery, diagrams, and embedded media follow the same corner radii so every embedded object reads as "framed" on the page.

## Components

Visual specs for the components that carry IdeaPot's identity. Behavior lives in EXPERIENCE.md; visuals live here.

- **`button-primary`** — the commit action ("Post comment", apply, send). `{colors.trust}` fill with white text in light; in dark it shifts to `{colors.accent-dark}` (cyan) with dark text and a faint glow. `{rounded.md}` corner, `{typography.ui}`. Primary is rare on screen — most actions are quiet ghost/outline controls — so when teal appears it reads as "this commits."

- **`comment-card`** — a first-class **rich-markdown object**, not a plain text bubble. `{colors.surface-raised}` body, `{colors.rule}` border, `{rounded.xl}` corner, prose in `{typography.doc-body}` serif. Renders full Markdown: prose, diagrams, math, code, tables — at the same fidelity as the document body. The **Clarification Agent** reply is a *machine utterance*, so it is styled as such, never as earned trust: a **neutral `{colors.ink-soft}` (`agent-accent`) `◇` avatar** (a hollow glyph, deliberately not the filled `◆` of the grounded-source trace) and an `agent` tag, **and it carries a `machine-asserted` epistemic badge** like any other model output. It must never wear `{colors.trust}` teal. The **composer** that authors these comments is a `{rounded.xl}` panel with **Write / Preview** tabs (the active tab marked by a 2px `{colors.trust}` underline, `{colors.accent-dark}` in dark), a quiet ghost-button Markdown toolbar (bold · italic · inline code · link, then a *render* group for diagram and math), and a footer pairing the `⌘↵` hint with the `button-primary` "Post comment".

- **`proposal-card`** — `{colors.surface-card}` ground, `{colors.rule}` border, `{rounded.lg}`. Anatomy top-to-bottom: mono `{colors.accent}` proposal ID (`P-12`) · serif title · **`Grounded · N sources`** in `{colors.trust}` with a `◆` marker · an italic causal line in `{colors.ink-soft}` ("Mina's comment caused this") · the epistemic badge · the dual consensus bar · the vote row. The grounding trace and causal chain are **mandatory anatomy** — a proposal that cannot show them does not render at all (it becomes silence).

- **`epistemic-badge`** — the tier stamp, restructured so demotion is **per-tier, carried by shape, never by a root style**. `human-verified`/`actively-approved`: `{colors.trust}` label and a **solid `{colors.trust}` border** on a `{colors.surface-card}` ground (AA 5.4:1). `lazy-passed`: `{colors.caution-on-badge}` label and a **solid `{colors.caution}` border** on card (AA 5.8:1), with an honest sub-line ("Passed without objection · delivered 03:14 · no reply by 09:00"). **`machine-asserted` — the ONLY dashed tier** — `{colors.machine-on-badge}` neutral label on a recessed `{colors.surface-inset}` fill with a **dashed `{colors.rule}` border** (AA 6.2:1), visibly the lowest. Set in `{typography.ui-label}`. The dashed-on-inset treatment is load-bearing *and unique to machine*: it is how the UI refuses to dress a model utterance as truth — **and because it works by shape, the label stays fully legible** (all four tiers clear AA; the machine tier is demoted, never dimmed into illegibility).

- **`vote-token`** — the tactile consensus mechanic. A round spendable token (`{rounded.full}`); remaining budget shown in `{typography.mono}` with the count tinted `{colors.accent}` ("Budget **4 left**"). Approve carries a `{colors.trust}` border; object/abstain are quiet outline controls. The paired **dual bar** below shows *naive* agreement (`{colors.dual-bar-naive}`, a deliberately neutral cool grey-blue) vs *weighted* agreement (`{colors.caution}`) with an explicit divergence note when they part — making "thin agreement where weight is high" visible.

- **`consensus-rail-segment`** — a 6px-wide, ~64px-tall rounded segment, one per section, stacked into the Consensus Rail. Color = section state from the ramp (`good`/`disputed`/`fragile`/`pending`(now blue `{colors.pending}`)/`untrusted`/`untouched`). Segments are separated by a 1px `{colors.rule}` hairline so boundaries are perceptible without relying on hue contrast. Positioned markers overlay it (`!` conflict, `▲` fragile, `◷` awaiting you). In dark each segment carries a faint glow.

- **`lens-toggle`** — the Convergence Lens selector (`Trust · Provenance · Activity`). `{colors.surface-raised}` ground, `{colors.rule}` border, `{rounded.md}`; the active lens label is tinted `{colors.trust}`. Quiet by default; it is an overlay control, not a primary action.

- **`dag-node`** — a node in the Provenance DAG canvas (the first-class third view). `{colors.surface-card}` ground, `{colors.rule}` border, `{rounded.md}`, mono label. Edges in `{colors.ink-faint}`. **Every node that represents AI-derived content carries its `epistemic-badge` tier as an always-on stamp** (`tier-stamp`) — the tier is *not* gated behind the Trust lens; the lens only changes emphasis (see EXPERIENCE → Convergence Lenses). The time-scrubber is a native focusable slider (see EXPERIENCE → Interaction Primitives). On dark, nodes carry the subtle SVG glow.

- **`automation-toggle`** — the convergence-automation pause/resume control + paused indicator in Session Control (and a compact echo in the workspace chrome and session row). It is the rare case where a state is **deliberately hueless**: pausing convergence is a *held* state, never a judgment, so the paused indicator uses a neutral `{colors.ink-soft}` label on a recessed `{colors.surface-inset}` fill (`paused-fill`) with a `⏸` glyph and a `{typography.mono}` "resumes in 1h 23m" countdown — **never** `{colors.trust}` (which would read as "good") and **never** `{colors.conflict}` (which would read as "error"). `{rounded.md}` corner, `{colors.rule}` border. The resume control is a quiet outline button (a `▶` glyph); resuming is not a primary/commit action. Color is never the only cue — the icon + label always carry the state (NFR-6).

- **`config-control`** — the inline editable Session Config knobs (consensus threshold, Lazy-Consensus window, Vote Budget) in Session Control. Quiet outline inputs/steppers on a `{colors.surface-card}` ground, `{rounded.DEFAULT}`, numeric values in `{typography.mono}`, field labels in `{typography.ui-label}`. Each control carries a **load-bearing helper** — "applies next round — this round is locked" — set in `{colors.ink-soft}` (the `helper` token; **never `{colors.ink-faint}`**, which is tertiary/disabled-only and would fail AA for real content). The control commits quietly; the honest "applies next round" copy replaces any generic "saved" affordance, making the D6 pinned-Round semantics visible at the point of edit.

- **`setup-stepper`** — the Onboarding wizard's progress spine (instance basics → providers → credentials → mounts → MCP/skills → health). Step state is carried by **weight, not hue**: done steps show a neutral `✓` in `{colors.ink-soft}`, the current step in full-weight `{colors.ink}`, upcoming steps in `{colors.ink-faint}` — set in `{typography.ui-label}`. No teal/green "success" coloring; the stepper is plumbing, not an achievement.

- **`health-check-row`** — a single connectivity/init result in Onboarding / Setup & Health. **Infra status, deliberately off the epistemic palette:** `✓ reachable` is a **neutral `{colors.ink-soft}` mark — never `{colors.trust}` teal** (a reachable service has not *earned epistemic trust*; conflating them would cheapen teal). `✗ unreachable` uses `{colors.conflict}` warm-brick (a genuine problem to fix, icon-redundant), `○ skipped` uses `{colors.ink-faint}`. The `checked 12:04` timestamp is `{typography.mono}`. Every state pairs an icon with a word — never color alone.

- **`secret-field`** — the write-only credential input (provider API key, git PAT, MCP server token). It **never renders a stored secret** — not even a masked echo; once set it shows only *"set · stored in the secret store"* in `{colors.ink-soft}` with a quiet replace affordance. `{colors.rule-strong}` border, `{rounded.DEFAULT}`. The contract `value-rendered: never` is load-bearing: secrets never reach the projection or the Provenance DAG (D14/D24).

- **`prompt-card`** — the **comment-as-prompt** object. When a comment opens with `@ai` or `/draft`, the {components.comment-card} composer flips into a *generation request*: a distinct frame — a **dashed `{colors.rule-strong}` request border** on `{colors.surface-card}`, a hueless `✦` intent glyph, intent copy in `{colors.ink-soft}` — so a request never reads like an utterance and **never** wears trust-teal. It is visibly *not* a normal comment card. The result it produces is a generated block carrying the `provenance-pill` (below) and a `machine-asserted` {components.epistemic-badge}.

- **`provenance-pill`** — `✦ AI draft · from {name}'s prompt`, the anchor stamped on AI-generated content. **Hueless by contract** — a neutral `{colors.machine-on-badge}` label on a `{colors.surface-inset}` pill (`{rounded.full}`), **never `{colors.trust}` teal and never an identity-hue** (the model is not a person and has not earned trust). The `✦` glyph is **decorative (`aria-hidden`)**; the accessible name is the text. It is a **cross-surface anchor** — it links back to the originating prompt-comment and forward to the content's DAG node, so a draft is always traceable to who asked for it.

- **`presence-chip`** — the co-presence atom; it separates **WHO from WHAT**. The **only** hued element is the avatar/monogram, tinted with one `{colors.identity-hue-1}`…`{colors.identity-hue-6}`; the chip body, glyph, and label are hueless. A non-color **glyph set** carries status — `◎` viewing · `✎` active (human edit or draft) · `✦` AI-generating (hueless) · `☾` away · `◌` stale-gone — paired always with a text label and the person's name. A **confidence-decay ramp** drives opacity present `1.0` → away `0.6` → stale-gone `0.35`, with stale rendered as a dashed, `◌`-marked *"last active …"* chip — **never** as a solid present chip. The **AI-generating** chip is the special case: a hueless `✦` shimmer, with the identity-hue appearing only on a small *attribution* avatar ("from X"); on completion the chip **morphs into the result `provenance-pill`**.

- **`region-maturity`** — the binary, user-visible settle state of a document region. **Cold / provisional** regions read as plain reading surface and accept edits and AI-generation directly. A **settled** region reads distinct (a calm `{colors.surface-raised}` fill + `{colors.rule-strong}` frame) with a hueless `◷` "lock this in?" invite. **Ratified** is the convergence climax — a **calm** settle treatment with an earned `{colors.trust}` `✓ Ratified` seal. This is one of the few places trust-teal is legitimately spent: ratification *is* team-earned epistemic trust (not health, not chrome), used restrained, never as a celebratory flash, and always carrying the word "Ratified" because color is never the only cue.

- **Focus (component state).** Every interactive element — buttons, vote tokens, rail segments, lens toggles, DAG nodes, palette rows, links — renders a **`{colors.focus-ring}` 2px solid outline with a 2px offset** when focus-visible (the offset gap shows the surface, guaranteeing ≥3:1 separation). The default browser outline is *never* relied upon (near-invisible on warm cream). Focus is a first-class state, not inherited — this is a keyboard-first product and the focus ring is the single most important pixel for that audience.

## Do's and Don'ts

| Do | Don't |
|---|---|
| Keep the **document the hero**; let chrome recede to the margins | Let convergence panels, toolbars, or badges out-shout the prose |
| Style **machine-asserted** items in muted neutral with a dashed border on a recessed inset — demote by **shape**, keeping the label fully AA-legible | **Ever** style a machine-asserted item like an approved (teal/green) one — or render a non-machine tier dashed, or demote machine by *dimming its contrast* |
| Render a **visible `{colors.focus-ring}` 2px outline + 2px offset** on every interactive element when focus-visible (≥3:1 vs adjacent surfaces) | Rely on the default browser outline (near-invisible on cream), or ship any keyboard-reachable control with no focus appearance |
| Keep **`{colors.pending}` (awaiting-you) on its blue, off the violet/presence axis**, always paired with `◷` | Let pending share the violet/presence hue, or resolve pending and presence to the same value in either register |
| Honor **`prefers-reduced-motion`**: disable glow pulsing and time-scrub auto-replay (step instead), gate non-essential transitions | Auto-animate the DAG replay or pulse glows when the user has asked for reduced motion |
| Reserve `{colors.trust}` for genuinely *earned* trust (human-verified, good consensus, grounded sources) | Spend teal/green on chrome, decoration, or to make something "look done" |
| Render **silence** (no grounded proposal) as a calm dashed empty state with honest copy | Render silence as a broken, loading-forever, or error state |
| Render disputes and conflict in **warm** amber/clay/brick | Use clinical alarm-red in the light theme; the system surfaces disagreement, not failure |
| Keep prose within the **64ch reading measure** | Let the reading column run edge-to-edge |
| Use `{colors.presence}` violet for live cursors only — off the semantic axis | Let presence share a hue with consensus or epistemic state (presence carries zero weight) |
| Let **color be a redundant cue**, always paired with an icon/label/text | Make color the *only* signal for epistemic tier or consensus state |
| Render **automation-paused** as a calm hueless *held* state — neutral inset + `⏸` icon + "nothing will lazy-pass until you resume" | Style pause as an alarm (conflict-red) or as "good" (teal), or signal it by color alone |
| Show a config edit as **"applies next round — this round is locked"** (D6 pinned-Round honesty), helper in `{colors.ink-soft}` | Show a generic "Saved" that hides the pinned-Round semantics, or set the helper in `{colors.ink-faint}` |
| Render a **health-OK** check as a neutral `✓` (`{colors.ink-soft}`) — infra status, icon-redundant | Use `{colors.trust}` teal for a reachable service (teal = *earned epistemic trust*, not connectivity) |
| Keep **secret fields write-only** — show only "set · stored in the secret store," offer replace | **Ever** echo a stored API key / PAT (even masked), or let a secret reach a projection / the DAG |
| State plainly that **onboarding confers no admin/owner role** (D33.f) | Give the operator an "admin" badge, role styling, or any governance affordance from setup |
| Carry trust via the epistemic badge/color system | Imply trust through elevation, size, or shadow |
| Carry **identity-hue only on the avatar / cursor / presence-chip**, always with a monogram + name | Put an identity-hue on content or a region (content/region color is maturity/trust), or signal identity by color alone |
| Render **AI activity as a hueless `✦`** (drafting chip, provenance pill), tagged `machine-asserted` | Color AI activity like a person (identity-hue) or like earned trust (teal) |
| Fade presence through the **confidence-decay ramp** and mark stale as *"last active …"* | Draw a **stale** presence as a fresh, solid, present cursor/chip |
| Spend trust-teal on **ratification** only — a calm earned `✓ Ratified` seal plus the word | Auto-flip a region to "Ratified" silently, or make ratification a celebratory teal flash |
| Keep light and dark as **one identity, two registers** | Let dark drift into a different personality than editorial-after-dark |
