# IdeaPot — UX Research Digest

Pre-extracted UX source (from PRD `prd-IdeaPot-2026-06-20/prd.md` + `architecture.md`). Used by the distill subagent to ground DESIGN.md / EXPERIENCE.md. Cite FR-/D- IDs.

## 1. User Journeys (UX-critical)

**UJ-1 — Daniel, a tech lead** (runs a BMAD workflow; 5-person team across **two time zones**). Imports BMAD output as **Artifact** into a new session → teammates leave **Comments asynchronously overnight** → **Async Clarification Loop** resolves ambiguous ones → Daniel **opens a Convergence Round** → **Synthesizer** shows source-grounded **Change Proposals** + **Variants** where comments conflict → team **votes** → agreed changes apply, disputes **carry over**. **Climax:** Artifact reaches **Ratified** with a **visible Weighted Consensus level per section** — Daniel **never scheduled a meeting**. Next round handles only carried-over disputes.

**UJ-2 — Priya, a senior architect** (outranks team; "tends to win by repetition"). Disputes a Proposal **three times with no new evidence** → a junior attaches a **benchmark link as Source Grounding** → Weighted Consensus weights the grounded position higher → Proposal adopted. **Climax:** outcome reflects evidence not rank; the **Provenance DAG shows exactly why, with no human confronting her directly**. Edge: if she later adds *genuinely new* evidence, the section **reopens (localized re-divergence)** not wholesale relitigation (FR-19).

**UJ-3 — Mina, a junior engineer in another time zone** (works **while the team sleeps**; her async input "gets lost"). Comments on three sections → **Clarification Loop confirms intent + Blast Radius while she's still online** → her clarified comments enter the next batch **with full attribution**. **Climax:** she **wakes to find her comments became concrete Change Proposals with her name on the causal chain**. Her **Vote Budget** lets her signal which points she cares about most.

**Async/timezone callout:** members are routinely **asleep while others converge**. Lazy Consensus must NOT auto-pass on wall-clock alone — it requires a **confirmed Delivery Receipt** (FR-18/FR-33, D9). UX must surface "pending items awaiting *you*," delivered-vs-seen state, and "this passed without you" honestly. → drives the "While You Slept" recap.

## 2. Surfaces implied by FRs

**Document editor (primary):** FR-1 import BMAD output → Artifact with stable span anchors + version history (re-import = new version, never silent overwrite). FR-2 select span → attach Comment (span/author/timestamp); anchors re-anchor or **mark stale, never silently drop**. FR-3 concurrent multi-cursor; others' comments appear without refresh (soft-real-time).

**Comment & clarification:** FR-2 all Comment Threads visible to all members. FR-4 ambiguous comments badged `clarifying` vs `clarified`. FR-5 Agent posts Clarification replies in-thread (attributed to Agent); author confirms/declines. FR-6 inferred **Blast Radius shown before any proposal**, confirm/correct.

**Convergence panel (proposals/variants):** FR-7 "Open Round" + list of included `clarified` comments. FR-8 **Change Proposal cards** showing ≥1 Source Grounding ref + causal chain (Comment/Member). FR-9 originating Member "lock intent"; locked proposals immutable (edit = new proposal). FR-10 **Conflict surfacing**. FR-11 **Variant cards** (each grounded, tagged to its Conflict). FR-12 fact-grounded **mediation panel**.

**Voting & consensus:** FR-13 vote for/against from budget. FR-14 **pairwise Variant comparison** → ranked/selected Variant. FR-15 **Vote Budget meter** (remaining visible, enforced, resets each Round). FR-16 **Weighted Consensus level + active threshold per section**; pseudo-consensus (high naive / low weighted) **flagged fragile**.

**State machine / ratification:** FR-17 always-visible "agreed / disputed / will-apply-this-round". FR-18 lazy-approval (+ deferred/escalated when delivery unconfirmed). FR-19 "Reopen section". FR-32 **Section Ratification badges + Document Milestone (Ratified)**; un-ratification visible on reopen.

**Notifications:** FR-33 per-member "items awaiting your response" inbox; delivered/seen Delivery Receipt distinct from online presence.

**Provenance & source-grounding (DAG third view):** FR-20 immutable event record. FR-21 **decision-archaeology traversal** from any applied change → comments/variants/evidence/votes. FR-22 **Ignored Warning** record (notes, never blocks). FR-31 **Export DAG**. FR-29 verify/deprecate grounding resource + propose-replacement consensus; dependent proposals flagged. FR-30 promote comment info → grounding trace.

**Session config / Constitution:** FR-15/16/18 settable threshold/budget/window; Constitution = Session Config first instance, changes recorded as amendments (D33).

**No UI (backend):** FR-23/24 (Context Curator + ACL — but ACL *effect* = hidden content/comments per FR-26), FR-25 adapter import, FR-27 daemon acquisition, FR-28 model routing (cost IS surfaced). CLI/daemon (migrate/replay/export) = developer-facing, light coverage.

## 3. Real-time & state model (constrains EXPERIENCE State Patterns / Interaction Primitives)

- **Server-authoritative + WS deltas (D5/D25/D26):** browser renders projection deltas over WebSocket (Leptos signals). Loading/empty/error render from projections only; never compute locally.
- **Presence (D21):** ephemeral, **outside the ledger, zero judgment weight**; cursors/typing/online in-memory, **single Axum node v1**. Presence is decorative — never drives consensus, **distinct from Delivery Receipts**.
- **Optimistic vs authoritative (D26):** **Comment creation may render optimistically** then reconcile by `command_id`. **Document body is NEVER optimistic** — changes only after a Proposal applies server-side (single-writer). Show a body "applying" state, not a speculative edit.
- **Epistemic honesty (D2/D8/D16):** LLM output is **"what the model said, not what is true"** — machine-asserted utterance. Status enum {`human-verified / actively-approved / lazy-passed / machine-asserted`}. **System may lose certainty, never manufacture it** — never imply "true," only the epistemic tier. **When it can't ground, no proposal is emitted — empty state = silence, by design** (NFR-5).
- **Cost as fact (D28/FR-28):** per-invocation token/cost recorded; per-session cost auditable — surface a cost ledger fact, not a guess.
- **Provenance legibility/export (D7/NFR-2/FR-31):** append-only, hash-chained, signed-checkpoint + Rekor-anchored. **Conflict state:** Postgres SSI conflict → server re-decide → UI shows transient retry, not data loss.

## 4. Trust / epistemic / transparency UX hooks (the differentiator)

- Every **Change Proposal card** shows its **Source-Grounding traces + originating Comment/Member causal chain** (FR-8, D2). A proposal that can't be grounded **doesn't appear** — visible silence (NFR-5).
- Each item carries a **visible epistemic-status badge**; **lazy-passed reads "passed without objection after confirmed opportunity," never "approved"** (D9/D16).
- **Pseudo-consensus flag** on high-naive/low-weighted (FR-16).
- **Ignored Warning** recorded visibly when a member proceeds past a flag — "the record speaks," no block (FR-22).
- **Decision archaeology**: any applied change traces to comments/evidence/votes (FR-21) — "git blame for decisions."
- **All threads visible to all members** (transparency-as-defense, within ACL) (FR-2).
- **Grounding decay/staleness** surfaced — stale certainty = fabricated certainty (D10); deprecated-resource proposals flagged until replacement agreed (FR-29).
- **Strategic:** surface **blast radius + epistemic debt at the moment of voting/signing**, not only after-the-fact.

## 5. Session Config & guardrails surfaced in UI

- **Consensus threshold** (default 75%) — settable, dynamic mid-session; per-section display (FR-16); mid-round change applies next Round (pinned at RoundOpened, D6).
- **Lazy-Consensus backstop window** (default 2h) — backstop only; primary trigger = Delivery Receipt + positive quorum (FR-18, D9).
- **Vote Budget** (default 5/Round, resets each Round) — remaining-budget meter, enforced (FR-15).
- **Constitution = Session Config** — changes recorded as **amendments in the DAG**; versioned data, not buried settings (D33). Forward-compat seam ships v1.
- Guardrails needing visible state: **no ungrounded proposal** (silence), **intent-fidelity lock** (FR-9), **symmetric evidence standard** (rank never weighted), **graceful degradation banner** when a provider is down (NFR-5).

## 6. Web crate / styling constraints

- **Leptos 0.8.x (Rust full-stack, WASM) on Axum**, SSR + hydrate. **`web/` renders UI projections only** (signals) — no domain logic in browser (deps: `kernel` + `wire`; application gated behind `ssr`). wasm/native split is a crate boundary — adapters out of WASM.
- **Component reuse caveat:** Leptos has a **smaller collaboration-UI component ecosystem than React** — rich **diff views and comment-thread widgets are hand-built** (no free-text co-edit, D4).
- **Anchoring (D4):** comments use **W3C Web Annotation selectors** (TextQuote prefix/suffix + TextPosition fallback); rebase failure → **orphan tray** UX.
- **Optimistic/authoritative boundary** is a `CONVENTIONS.md` rule the UX must honor (comments optimistic; body authoritative-only).
