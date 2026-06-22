---
title: IdeaPot
status: final
created: 2026-06-20
updated: 2026-06-21
inputs:
  - ../../briefs/brief-IdeaPot-2026-06-20/brief.md
  - ../../briefs/brief-IdeaPot-2026-06-20/addendum.md
  - ../../../brainstorming/brainstorming-session-2026-06-20-001.md
  - ../../research/domain-ideapot-competitive-differentiation-in-ai-native-document-convergence-tools-research-2026-06-21.md
---

# PRD: IdeaPot
*Working title — confirm.*

## 0. Document Purpose

This PRD is for the builder (a personal build blueprint), and for the downstream UX, architecture, and epics workflows that consume it. It is structured around a Glossary-anchored vocabulary, features with globally-numbered Functional Requirements (FRs) nested beneath them, cross-cutting NFRs and guardrails in their own sections, and assumptions tagged inline (`[ASSUMPTION: ...]`) and indexed in §9. **FR IDs are global and stable**: an FR keeps its number even when placed in an earlier feature section, so IDs may be non-contiguous within a section (e.g., FR-31 appears under §4.7). Downstream artifacts should reference FRs by ID, not by position.

It builds on, and does not duplicate, the finalized **Product Brief** (`briefs/brief-IdeaPot-2026-06-20/brief.md`) and its **addendum** (full 10-agent architecture, convergence data model & state machine §C, rejected alternatives §D, sources §E, design philosophy §F). Deep technical "how" — agent internals, model-routing mechanics, transport between web and daemon — lives in `addendum.md` and in the forthcoming architecture document, not in this PRD.

Scope is the **MVP**: the minimal end-to-end convergence loop. The full agent panel and decision-quality analytics are explicitly deferred (§5, §6.2).

**Architecture reconciliation (2026-06-21).** This PRD has been reconciled with the finalized architecture (`architecture.md`). Substantive changes: the Lazy Consensus redesign (FR-18, architecture D9), delivery-confirmed notification (new FR-33, D9), model cost recorded as provenance facts (FR-28, D28), and the constitution-as-data forward-compat seam (§6.2, D33). Open Questions 5/8/9/10 are now resolved with pointers to their governing architecture decisions. FR IDs now run FR-1…FR-33.

**UX reconciliation (2026-06-21).** A focused pass following the `bmad-ux` workflow added **FR-34** (rich-markdown & diagram rendering across the document body and Comments via a single Shared Renderer) and **NFR-6** (accessibility — regulated-bones), with matching Glossary terms and light notes on FR-33 (the "While You Slept" recap) and FR-20/FR-21 (the first-class Provenance DAG canvas). FR IDs now run FR-1…FR-34; NFRs NFR-1…NFR-6. Technology choices (Tailwind/styling, the shared rendering port) live in the architecture, not this PRD. `status` remains `final`.

**Session control reconciliation (2026-06-21).** A second focused pass surfaced the per-session control surface that the FRs implied but never named. It added a new feature **§4.11 Session Control & Configuration** with **FR-35** (view/manage the Session Config and related controls), **FR-36** (pause/resume convergence automation — a *Clock-Freeze* that suspends time-driven advancement without blocking manual actions; default 2-hour freeze), and **FR-37** (manage the input & source set the Local Daemon may read), plus Glossary terms (*Convergence Automation*, *Clock-Freeze*, *Input & Source Set*) and an extension of the **Session Config** definition (automation pause state + optional per-Round cost ceiling). The cost-ceiling assumption is resolved into that surface. Mechanics (the pause as event-sourced state, the session-scoped source allowlist, cost-ceiling enforcement) live in the architecture (D36/D37, D28). FR IDs now run FR-1…FR-37. `status` remains `final`.

**Onboarding reconciliation (2026-06-21).** A third focused pass added the one-off **Onboarding & Instance Setup** wizard (re-runnable as a Setup & Health view) needed to initialize the instance before convergence can run. New feature **§4.12** with **FR-38** (the wizard + instance basics + health, **infrastructure-only / confers no governance authority** per architecture D33.f), **FR-39** (LLM providers + API keys + **non-billable** connectivity checks + secret custody), **FR-40** (git auth / PAT acquisition credentials), **FR-41** (**read-only** host volume mounts for local document access), **FR-42** (MCP servers & skills registry — registration ships v1, Agent invocation is a deferred forward-compat seam). Glossary +*Onboarding (Setup & Health)*, *Secret Store*, *Host Volume Mount*, *MCP Server*, *Skill*; a Secret-custody guardrail; §6.1 / §6.2 updated. Mechanics (secret custody, non-billable health probe, filesystem acquisition, MCP/skill seam) live in the architecture (D38–D41). **A hard invariant throughout: secrets — API keys, PATs, signing keys — live in the secret store and never enter the Provenance DAG** (D14/D24). FR IDs now run FR-1…FR-42. `status` remains `final`.

**Convergence-decision & real-time-collaboration reconciliation (2026-06-21).** A fourth focused pass (a party-mode readiness session) hardened the convergence decision rule and the multiplayer surface. It added **FR-43** (Comment-as-Prompt generation — `@ai`/`/draft` in a Comment populates the target region, rendered as a distinct Prompt card with a hueless "✦ AI draft" provenance marker and a distinct generation event; §4.1), **FR-44** (Region Maturity & Ratification — `cold | settled`; a region becomes settled only via an explicit `RegionRatified` act, after which any change routes to a change-proposal → vote; §4.6, refining FR-32), **FR-45** (the **Consent / reasoned-objection decision rule** — authority is the outcome not a person's permission; source-inherited fail-closed eligibility; one-person-one-vote in v1 with role/explicit weighting deferred; settle on no-unresolved-reasoned-objection with dissent preserved even when overruled; 2/3-supermajority deadlock fallback; lazy-consensus on change-proposals suppressed during clock-freeze; quorum and rule-parameters pinned at round-open — reconciling §4.5/FR-16), and **FR-46** (Real-Time Collaboration & Presence — honest, decaying region-level presence that never enters the durable record, plus non-destructive optimistic conflict resolution; new **§4.13**). It added **NFR-7** (real-time propagation performance with correctness counter-metrics), made **NFR-5** a dependency-by-dependency degradation matrix, and made **NFR-6** measurable (WCAG 2.1 AA, zero-violation a11y gate, generative/async and presence-announcement obligations). Glossary +*Comment-as-Prompt*, *Consent / Reasoned Objection*, *Eligibility (source-inherited)*, *Lazy-Consensus (change-proposal)*, *Presence (ephemeral)*, *Region Maturity*, *Ratification*. FR IDs now run FR-1…FR-46; NFRs NFR-1…NFR-7. Mechanisms live in the architecture. `status` remains `final`.

## 1. Vision

IdeaPot is a **team convergence engine for AI-generated artifacts**. As AI drafts PRDs, ADRs, design docs, and RFCs faster than teams can agree on them, the bottleneck moves from *generating* an artifact to *converging a team on it* — turning many people's comments into an agreed-upon, accountable, version-controlled result. Today that work is manual and lossy: run a workflow locally, paste into Confluence, hold a meeting, hand-collect comments, re-feed an AI, repeat — with no record of which comment caused which change, or why.

IdeaPot closes that loop. Comments attach to an AI-drafted **Artifact**; the system **clarifies intent, batches input, and proposes evidence-backed changes**; the team **votes on concrete Change Proposals and Variant comparisons**; agreed changes apply while disputed ones carry over; and every step is recorded in an immutable **Provenance DAG** — `git blame` for decisions.

Two principles govern every requirement: *trust is the scarce resource* (a bad suggestion is worse than none — when uncertain, the system stays silent) and *organizational power is neutralized by structure, not policy* (Weighted Consensus applies the same evidence standard to a junior engineer and a senior architect). The MVP wedge is **BMAD-method workflow outputs**; the engine is artifact-agnostic by design, so BMAD is the first adapter, not the ceiling.
## 1.5 Competitive Differentiation

*Reconciliation (2026-06-21): this section distills the domain-research report (`research/domain-ideapot-competitive-differentiation-in-ai-native-document-convergence-tools-research-2026-06-21.md`) into the PRD so downstream UX/architecture/epics workflows inherit a sourced differentiation thesis, not just the brief's narrative. It complements — does not replace — the Brief's "What Makes This Different" and "Honest moat assessment."*

**Positioning.** Antigravity builds code. Claude Design co-creates. Google Docs summarizes comments. **None converges a team accountably.** IdeaPot is the decision-convergence layer for the AI-generation era: the place a team goes when AI has drafted an artifact and humans must accountably agree on it. The named competitors occupy *adjacent* spaces (agentic code, AI co-authoring, AI-assisted docs); IdeaPot occupies the convergence seam between them.

**Whitespace (verified, June 2026).** A targeted competitor search found **no direct entrant** closing a comment→AI-regeneration loop with structured voting and decision provenance. The closest analogs are single-user PRD/RFC template pipelines (GitHub/Cursor repos) and AI *PRD generators* (Miro, Bit.ai) — generation tools, not convergence engines. Doc suites summarize comments; agentic IDEs orchestrate over code only; deliberation tools (Pol.is, Remesh) converge *opinions*, not iterating *artifacts*, and cluster votes without weighting by evidence; ADR tooling records decisions statically. IdeaPot's seam is unclaimed. `[Confidence: high — research report §Competitive Landscape.]`

**Moats, ranked by defensibility (lead with Tier 1):**

- **🥇 Tier 1 — structural (incumbents cannot fast-follow).**
  1. **Decision provenance DAG.** Simultaneously a product feature (decision archaeology — `git blame` for decisions), a *compounding* asset (decision memory grows more valuable daily and cannot be retroactively reconstructed by a competitor), and a *compliance* asset (EU AI Act 2026 audit-trail enforcement makes immutable, tamper-evident decision logs a regulatory requirement; IdeaPot is audit-ready by design — research report §Regulatory & Standards Focus).
  2. **Evidence-weighted (anti-gaslighting) consensus.** A governance *philosophy* — reliability-corrected agreement weighted by evidence quality, vote intensity, and Member relevance — not a model call. The same evidence standard applies to a junior engineer and a senior architect. No surveyed competitor has a governance philosophy; they have approval buttons.
- **🥈 Tier 2 — assembly (the combination is the moat).**
  3. **Closed comment→regeneration loop + variant voting** — the two first-class votable objects (Change Proposal; Variant A/B/C pairwise) are structurally absent everywhere surveyed.
  4. **Heterogeneous-model adversarial pre-review (Refuter, v2)** — frontier models chosen so biases cancel; grounded in peer-reviewed adversarial-multi-agent literature (research report §Technology & Moat Trends).
- **🥉 Tier 3 — distribution (credible; pair, never lead alone).**
  5. **BMAD wedge + open-source core** — a distribution moat reinforced by the 2026 enterprise trend toward transparent, auditable, open AI tooling (Model Openness Framework, anti-openwashing). Not sufficient on its own; always paired with Tier 1–2.

**Anti-positioning (do NOT compete on).** Agentic code generation (Antigravity/Cursor/Windsurf); AI co-authoring of visuals/docs (Claude Design/Docs); comment summarization (free in every suite); multi-agent orchestration *per se* (commoditized by Antigravity 2.0 and Copilot Studio); generic real-time co-editing (table stakes). These are fast-follow losses.

**Competitive risk (carried, web-verified).** Notion Agents, Antigravity, and Rovo are visibly advancing on adjacent primitives in 2026 and *could* add comment-regeneration. The defense is compounding provenance lock-in: every team that ratifies decisions inside IdeaPot creates switching costs competitors cannot reverse-engineer. This hardens Brief's "honest moat assessment" — execution speed is not a moat; provenance + evidence-weighting are, because they require a coherent data model and a governance philosophy, not another model call, and they compound in value over time.


## 2. Target User

### 2.1 Jobs To Be Done

- **Converge a team on an AI-drafted artifact** without manual comment-collection or a mandatory meeting for every iteration.
- **Know why each decision was made** — trace any ratified change back to the comment, objection, and evidence that drove it.
- **Stop the loudest/highest-ranked voice from winning by default** — let evidence, not volume or title, carry weight.
- **Move forward on what's agreed** without being blocked by one unresponsive or dissenting member.
- **Keep sensitive context inside the team's trust boundary** while still letting AI assemble useful, source-grounded suggestions.
- *(Builder's own JTBD)* Replace my personal BMAD → Confluence → Teams → re-feed loop with one integrated, accountable system.

### 2.2 Non-Users (v1)

- Teams wanting an **AI delegate** that decides on a member's behalf. IdeaPot deliberately does **not** do representation — it augments human decisions, never replaces them.
- Large-population public deliberation (Pol.is/Remesh territory) — IdeaPot converges a *bounded team* on a *single iterating Artifact*, not crowds on opinions.
- Pure real-time co-authoring with no convergence/decision needs (Google Docs already serves that).

### 2.3 Key User Journeys

- **UJ-1. Daniel, a tech lead, takes an AI-drafted PRD from draft to ratified without a meeting.**
  - **Persona + context:** Daniel runs a BMAD workflow and gets a first-draft PRD; his 5-person team spans two time zones.
  - **Entry state:** authenticated; he imports the BMAD output as an **Artifact** into a new convergence session.
  - **Path:** teammates leave **Comments** asynchronously overnight → the **Async Clarification Loop** resolves ambiguous ones → Daniel opens a **Convergence Round** → the **Synthesizer** presents Source-Grounded **Change Proposals** and, where comments conflict, **Variants** → the team **votes** → agreed changes apply, disputes **carry over**.
  - **Climax:** the Artifact reaches a ratified state with a visible **Weighted Consensus** level per section; Daniel never scheduled a meeting.
  - **Resolution:** a ratified document plus a complete **Provenance DAG**; the next round handles only carried-over disputes.

- **UJ-2. Priya, a senior architect, is overruled by evidence — and the system records it fairly.**
  - **Persona + context:** Priya outranks most of the team and tends to win by repetition.
  - **Path:** she disputes a Change Proposal three times without new evidence; a junior engineer attaches a benchmark link as **Source Grounding**. Weighted Consensus weights the grounded position higher; the Proposal is adopted.
  - **Climax:** the outcome reflects evidence, not rank — and the Provenance DAG shows exactly why, with no human having to confront her directly.
  - **Edge case:** if Priya later adds genuinely new evidence, the section can be reopened (localized re-divergence) rather than relitigated wholesale.

- **UJ-3. Mina, a junior engineer in another time zone, contributes overnight and is heard.**
  - **Persona + context:** Mina works while the rest of the team sleeps and often feels her async input gets lost.
  - **Path:** she comments on three sections; the Clarification Loop confirms her intent and blast radius while she's still online; her clarified comments enter the next batch with full attribution.
  - **Climax:** she wakes to find her comments became concrete Change Proposals with her name on the causal chain — not buried in a meeting she couldn't attend.
  - **Resolution:** her **Vote Budget** lets her signal which of her points she cares about most.

## 3. Glossary

*Downstream workflows and readers must use these terms exactly. FRs, UJs, and SMs use Glossary terms verbatim.*

- **Artifact** — the AI-generated document under convergence (e.g., a BMAD-drafted PRD). The single object a session converges on.
- **Convergence Session** — a bounded engagement in which a team converges on one Artifact; governed by a Session Config and recorded in one Provenance DAG.
- **Member** — a human participant in a convergence session.
- **Agent** — an AI participant performing a defined role (e.g., Synthesizer).
- **Comment** — feedback from a Member anchored to a span of the Artifact.
- **Comment Thread** — a Comment plus its replies and Clarifications. Signal, not a ballot.
- **Rich-Markdown Comment** — a Comment authored and rendered as first-class rich markdown (headings, tables, code, math, mermaid-class diagrams) via the Shared Renderer, not plain text; composed with a markdown toolbar and Write/Preview (FR-34).
- **Shared Renderer** — the single rendering component that turns markdown and diagram sources into sanitized, non-executable output, used identically across the document body, Change Proposals, Variants, and Comments to guarantee consistent fidelity (FR-34).
- **Comment-as-Prompt** — a generation request authored inside a Comment by addressing the AI (`@ai` or `/draft`); the AI populates the Comment's target region and the result renders as a distinct **Prompt card** carrying a hueless "✦ AI draft · from {author}'s prompt" provenance marker (never the trust-signal color) and a distinct generation event in the Provenance DAG, traceable to the originating prompt-Comment. One of the two authoring paths (the other is direct edit). Distinct from a *Rich-Markdown Comment* (human-authored) (FR-43).
- **Clarification** — an Agent-initiated reply on a Comment Thread that resolves the Comment's intent and Blast Radius before it enters convergence.
- **Blast Radius** — the scope of the Artifact a Comment (or resulting change) would affect.
- **Convergence Round** — one cycle that collects clarified Comments, generates proposals, collects votes, and applies or carries over results. Also "Batch."
- **Change Proposal** — a concrete, Source-Grounded edit to the Artifact. A votable object.
- **Variant** — one of several alternative Change Proposals that resolve the same Conflict. Compared pairwise. A votable object.
- **Conflict** — two or more Comments or Change Proposals that cannot all be satisfied simultaneously.
- **Vote** — a Member's allocation of Vote Budget for or against a Change Proposal or Variant.
- **Vote Budget** — the finite number of votes a Member may allocate per Convergence Round (configurable, default 5), reset each Round; concentration expresses preference intensity.
- **Session Config** — the per-session configurable parameters governing convergence: consensus threshold (default 75%), Lazy-Consensus backstop window (default 12 hours), Vote Budget (default 5 per Round), the convergence-automation pause state (Clock-Freeze, default 2-hour time-box), and an optional per-Round cost ceiling. Settable, including dynamically during a session, from the Session Control & Configuration surface (FR-35); rule changes take effect from the next Round (architecture D6).
- **Constitution** — the team's governing policy parameters (consensus threshold, Vote Budget, weighting, grounding, and lazy-consensus rules) treated as versioned **data**, not hardcoded logic. In the MVP the Constitution is the **Session Config** (its first, manually-set instance), and changes are recorded as amendments in the Provenance DAG; the self-amending, team-converged Constitution and its Guardian are deferred (§6.2). The data-as-policy seam ships in v1 (architecture D33).
- **Weighted Consensus** — agreement level computed as Σ(approval × weight) / Σ(weight), where weight is a function of evidence quality, vote intensity, and Member relevance to the affected section. In v1 the *decision rule* is **Consent / Reasoned Objection** with one-person-one-vote (FR-45); this computation is retained as a fragility / pseudo-consensus signal and as the **deferred explicit-weighting seam** (evidence-quality and relevance weighting are post-v1), not the v1 pass/fail gate.
- **Consent / Reasoned Objection** — the v1 convergence decision rule: a region settles when there is **no unresolved reasoned objection**, not when a bare numeric threshold is crossed. A reasoned objection is a first-class, recorded act that blocks until addressed or overruled through a defined escalation, and is **preserved in the Provenance DAG as dissent even when overruled**. Deadlock fallback = a **2/3 supermajority within quorum** (FR-45).
- **Eligibility (source-inherited)** — who may vote on a region, inherited from the contributed source's access (the source-inherited ACL, FR-26), never granted by whoever installed the instance (FR-38). An empty or unknown roster **fails closed** — nothing passes (FR-45).
- **Lazy Consensus** — the rule that a Member's silence on an item counts as approval **only after that Member's opportunity to respond is exhausted** (a confirmed Delivery Receipt plus an elapsed active-window). Silence without a confirmed opportunity is never approval; the wall-clock window (default 12h, Session Config) is a backstop, not the primary trigger (FR-18; architecture D9).
- **Lazy-Consensus (change-proposal)** — the consent-model application of Lazy Consensus to **change-proposals only**: a Member's silence counts toward approval only after the lazy-consensus window (Session Config; default 12h) and is **suppressed during a Clock-Freeze** (FR-36); it can never produce a region's **first** Ratification, which always requires at least one affirmative act (FR-45). See *Lazy Consensus* (the opportunity-based, delivery-confirmed mechanism, FR-18) — the **same single backstop window** (default 12h, Session Config). The Clock-Freeze *pause* time-box (default 2h, FR-36) is a separate, unrelated knob.
- **Opportunity Exhaustion** — the per-Member precondition for Lazy Consensus: the item was delivered to the Member with a confirmed Delivery Receipt and an active-window elapsed without objection.
- **Delivery Receipt** — an append-only fact that a pending item was delivered to a Member and acknowledged. Distinct from presence (being online); Lazy Consensus reads Delivery Receipts, not presence (FR-33).
- **Presence (ephemeral)** — live co-presence on the shared Artifact — who is present and where (region-level in v1) — with honest, decaying states: viewing, active (editing/drafting), AI-generating-on-behalf-of a Member, away, and stale/gone. Presence and cursor data are **ephemeral and never part of the durable Provenance DAG** (FR-46; NFR-7). Distinct from a *Delivery Receipt* (a durable acknowledgement fact) and from real-time comment propagation (FR-3).
- **Convergence Automation** — the session's automatic, time-driven advancement: the Lazy-Consensus opportunity timers and the lifecycle driver's backstop Round-close. A Member can pause it (Clock-Freeze) and resume it; pauses are recorded facts and never let silence become approval (FR-36).
- **Clock-Freeze** — the paused state of Convergence Automation: time-driven progression (lazy-pass, backstop Round-close, Opportunity-Exhaustion window elapse) is suspended while manual actions continue (FR-36).
- **Carry-Over** — a disputed item deferred, unapplied, to the next Convergence Round.
- **Section Ratification** — the state of an Artifact section once all its Change Proposals are agreed/applied and no disputes remain open for it.
- **Region Maturity** — a region's (a span/section of the Artifact) editability state, **derived from recorded events** (not a hidden setting): `cold` (a.k.a. provisional — accepts direct edits and AI generation) or `settled` (reached only by an explicit Ratification; any later change routes to a change-proposal → vote) (FR-44).
- **Ratification** — the deliberate convergence "lock-in" act (`RegionRatified`) that moves a region from `cold` to `settled`; the **first** Ratification of a region requires at least one affirmative action and is never reached by pure silence (FR-44, FR-45). The region-level refinement of *Section Ratification* (FR-32): no-open-disputes is a precondition, the explicit act is the trigger.
- **Document Milestone** — the state in which all sections of an Artifact are ratified; the Artifact is **Ratified** at this milestone.
- **Ratified** — the terminal converged state of an Artifact (all sections ratified); what UJs and SM-2 mean by "ratified."
- **Source Grounding** — the requirement that every Change Proposal link to verifiable references (code, docs, prior decisions, data). No grounding → no proposal.
- **Provenance DAG** — the immutable, append-only graph recording every Comment, Clarification, Change Proposal, Variant, Vote, application, Carry-Over, and Ignored Warning.
- **Ignored Warning** — a recorded instance of a Member proceeding past a system-flagged concern.
- **Synthesizer** — the Agent that digests clarified Comments into Change Proposals and Variants.
- **Context Curator** — the Agent that assembles the per-Member, shared, and relevance-scoped context other Agents consume.
- **Provenance Tracker** — the Agent that records the Provenance DAG; the only Agent that is never silent.
- **Adapter** — a module that imports a given artifact type into an Artifact (MVP ships the BMAD Adapter).
- **Local Daemon** — the local-side process that performs context acquisition and model routing within the team's trust boundary.
- **Input & Source Set** — the session's Artifact (and its versions) plus the context-acquisition sources the Local Daemon may read, managed from the Session Control & Configuration surface (FR-37).
- **Onboarding (Setup & Health)** — the one-off first-run wizard, re-runnable as a Setup & Health view, that initializes instance infrastructure (LLM providers, acquisition credentials, host volume mounts, MCP/skills, instance basics) and runs connectivity/init checks. It configures infrastructure only and **confers no governance authority** (FR-38; architecture D33.f).
- **Secret Store** — the credential-custody mechanism (OS-keyring / age-encrypted file / KMS) that holds LLM provider API keys, git PATs, and signing keys. **Secrets in the Secret Store never enter the Provenance DAG** (FR-39/40; architecture D14/D24).
- **Host Volume Mount** — a **read-only** host path the Local Daemon is permitted to read for local-document acquisition; an entry in the daemon's capability manifest, selectable into a session's Input & Source Set (FR-41).
- **MCP Server** — an external Model Context Protocol server registered with the application to make tools/resources available to Agents. v1 registers and surfaces availability; Agent invocation is a forward-compat seam (FR-42).
- **Skill** — a registered, reusable Agent capability available to the application. v1 registers and surfaces availability; invocation is a forward-compat seam (FR-42).

## 4. Features

### 4.1 Document & Comment Canvas

**Description:** The web surface where a Member reads the Artifact, anchors Comments to spans, and watches convergence state. Real-time multiplayer so multiple Members can comment concurrently. Comment Threads are visible to all Members (transparency-as-defense). Realizes UJ-1, UJ-3.

**Functional Requirements:**

#### FR-1: Import an artifact into a convergence session
A Member can import a BMAD workflow output (via the Adapter) as an **Artifact** to start a session.
**Consequences (testable):**
- A supported BMAD output renders as an Artifact with stable span anchors.
- The original source reference is retained for Source Grounding and access inheritance.
- Re-importing an updated source creates a new Artifact version, not a silent overwrite.

#### FR-2: Anchor comments to artifact spans
A Member can attach a **Comment** to any span of the Artifact.
**Consequences (testable):**
- A Comment stores its anchored span, author, and timestamp.
- Anchors survive subsequent applied Change Proposals (re-anchor or mark stale, never silently drop).
- All Members can see all Comment Threads on the Artifact.

#### FR-3: Real-time multiplayer presence
Multiple Members can view and comment on the same Artifact concurrently.
**Consequences (testable):**
- Concurrent Comments from different Members do not collide or overwrite.
- A Member sees others' new Comments without manual refresh. `[ASSUMPTION: soft-real-time, sub-second–few-second propagation acceptable for MVP.]`

#### FR-34: Rich-markdown and diagram rendering — document and comments
The Artifact body **and** Comment Threads render rich markdown — headings, prose, tables, code with syntax highlighting, math, and diagrams (mermaid-class). Comments are **first-class rich-markdown objects** — composed with a markdown toolbar plus Write/Preview — not plain text.
**Consequences (testable):**
- A single **Shared Renderer** produces consistent fidelity across the document body, Change Proposals, Variants, and Comments (one renderer, one feature set, four surfaces).
- A Comment (a **Rich-Markdown Comment**) is authored and rendered with the same renderer and feature set as the document body, including diagrams and math inside the Comment Thread.
- Rendering produces **sanitized output with no script execution**; untrusted comment markdown and diagrams are sandboxed so no active content reaches another Member.
- A diagram or math source that fails to render degrades to a legible placeholder/error, never to executed or raw unsafe output.

#### FR-43: Comment-as-prompt generation
A Member has two authoring paths into the Artifact: (a) **direct edit** in the document window, and (b) **comment-as-prompt** — writing `@ai` or `/draft` in a Comment is interpreted as a generation request that populates the target region. Addressing the AI flips the composer mode; the result renders as a distinct **Prompt card**. Distinct from FR-34 (human-authored Rich-Markdown Comments).
**Consequences (testable):**
- Addressing a Comment to the AI (`@ai` / `/draft`) switches the composer into generation mode and produces content into the Comment's target region, not a plain reply, rendered as a distinct Prompt card.
- Generated content carries a **hueless "✦ AI draft · from {author}'s prompt" provenance marker** — the trust-signal color is never used for it — with a non-color accessible name (NFR-6).
- The generation is recorded as a **distinct generation event** in the Provenance DAG (FR-20), traceable to the originating prompt-Comment and its author.
- A comment-as-prompt into a `cold`/provisional region populates that region directly; into a `settled` region it is routed as a change-proposal → vote, never applied silently (FR-44).

### 4.2 Async Clarification Loop

**Description:** The moment a Comment appears, the system evaluates whether its intent and Blast Radius are clear. Ambiguous Comments get an Agent **Clarification** reply, iterating until clear. Clarification is a *precondition* for entering a Convergence Round — nothing ambiguous reaches batch synthesis. Runs asynchronously per Member (a member clarifies on their own time). Realizes UJ-3.

**Functional Requirements:**

#### FR-4: Detect ambiguous comments
The system can assess whether a Comment's intent and Blast Radius are sufficiently clear to act on.
**Consequences (testable):**
- A Comment lacking clear intent or scope is marked `clarifying`, not `clarified`.
- A Comment judged clear is marked `clarified` and is eligible for the next Convergence Round without a Clarification.
- `[ASSUMPTION: the clarity judgment in FR-4 is model-based and inherently heuristic; the bar is refined over time rather than fixed numerically.]`

#### FR-5: Iteratively clarify with the author
The system can reply on the Comment Thread to elicit the author's true intent and Blast Radius, repeating until clear.
**Consequences (testable):**
- Each Clarification is posted as a reply attributed to the Agent and recorded in the Provenance DAG.
- A Comment leaves `clarifying` state only when the author confirms intent (or explicitly declines, which is recorded).
- Clarification happens asynchronously and does not block other Members.

#### FR-6: Infer and present blast radius before any change
For a clarified Comment, the system computes its Blast Radius before generating any Change Proposal.
**Consequences (testable):**
- Blast Radius is computed and shown prior to proposal generation, not after.
- The author can confirm or correct the inferred Blast Radius.

### 4.3 Batch Convergence & Change Proposals

**Description:** A Convergence Round collects clarified Comments and the Synthesizer digests them into **Source-Grounded Change Proposals**. The system reacts in batches, not per-keystroke, to prevent document churn. Each Proposal is intent-faithful (it reflects confirmed author intent, not unilateral AI improvement) and attributes its causal chain to the originating Member. Realizes UJ-1, UJ-2.

**Functional Requirements:**

#### FR-7: Open and collect a convergence round
A Member can open a Convergence Round that collects all currently-clarified Comments for batch processing.
**Consequences (testable):**
- Only Comments in `clarified` state are included.
- Comments still `clarifying` are excluded and remain for a later Round.

#### FR-8: Generate source-grounded change proposals
The Synthesizer can produce a **Change Proposal** for each actionable clarified Comment, each linked to verifiable references.
**Consequences (testable):**
- Every Change Proposal carries at least one Source Grounding reference; a proposal that cannot be grounded is **not emitted** (silence over hallucination).
- Each Change Proposal records the originating Comment(s) and Member(s) as its causal chain.
- A Change Proposal expresses confirmed author intent; it does not bundle unrequested adjacent edits. `[ASSUMPTION: "intent-faithful" = no scope expansion beyond the clarified comment and its confirmed Blast Radius.]`

#### FR-9: Lock in an approved change to author intent
When the originating Member confirms a Change Proposal reflects their intent, the system locks that intent so downstream voting concerns adoption, not re-interpretation.
**Consequences (testable):**
- A locked Change Proposal records the approving Member and the approved context in the Provenance DAG.
- Editing a locked Proposal's intent requires a new Proposal (the lock is not silently mutated).

### 4.4 Variant Comparison & Conflict Resolution

**Description:** When clarified Comments conflict, the Synthesizer does not pick a winner — it generates **Variants** (alternative Change Proposals) and the system mediates with fact-grounded references. Variants are resolved by pairwise comparison (higher reliability than absolute scoring). Realizes UJ-1.

**Functional Requirements:**

#### FR-10: Detect conflicts among comments and proposals
The system can detect when two or more clarified Comments or Change Proposals cannot all be satisfied.
**Consequences (testable):**
- A detected Conflict is surfaced to Members with the conflicting items identified.
- Conflicting Comments do not silently produce a single merged Proposal.

#### FR-11: Generate variants for a conflict
The Synthesizer can produce competing **Variants** that each resolve a Conflict differently.
**Consequences (testable):**
- Each Variant is independently Source-Grounded.
- Each Variant records which Conflict it addresses.

#### FR-12: Fact-grounded mediation
The system can present verifiable references relevant to a Conflict to help Members converge.
**Consequences (testable):**
- Mediation material is rooted in input resources/references; fabricated context is never presented.
- Mediation content is recorded in the Provenance DAG.

### 4.5 Voting & Weighted Consensus

**Description:** Members vote on the two votable objects — **Change Proposals** (adopt?) and **Variants** (pairwise compare) — allocating a finite **Vote Budget** to express intensity. The system computes **Weighted Consensus** (evidence × intensity × relevance), distinguishing robust agreement from pseudo-consensus. Realizes UJ-1, UJ-2, UJ-3.

**Functional Requirements:**

#### FR-13: Vote on change proposals
A Member can vote for or against a Change Proposal using their Vote Budget.
**Consequences (testable):**
- A Member's allocation cannot exceed their remaining Vote Budget for the session.
- Each Vote is attributed and recorded in the Provenance DAG.

#### FR-14: Pairwise vote on variants
A Member can express a pairwise preference among Variants of a Conflict.
**Consequences (testable):**
- Variant preferences resolve to a ranked/selected Variant per Conflict.
- The selected Variant becomes the Change Proposal carried into apply/carry-over.

#### FR-15: Finite vote budget with intensity
Each Member has a finite Vote Budget per Convergence Round (configurable via Session Config, default 5) which they may concentrate to signal intensity. The budget resets each Round.
**Consequences (testable):**
- Concentrating budget on one item increases its weight contribution from that Member.
- Budget remaining is visible to the Member and enforced; allocation cannot exceed the per-Round budget.
- The budget resets at the start of each Convergence Round.
- The per-Round budget value is set in Session Config (default 5).

#### FR-16: Compute weighted consensus against a configurable threshold
The system computes a **Weighted Consensus** level per Change Proposal/section as Σ(approval × weight) / Σ(weight), and compares it against the Session Config threshold (default 75%).
**Consequences (testable):**
- Weight reflects evidence quality, vote intensity, and Member relevance to the affected section.
- An item at or above the threshold is `agreed`; below it is `disputed`.
- The threshold is set in Session Config (default 75%) and can be changed dynamically during the session; threshold changes are recorded in the Provenance DAG.
- A high naive-approval / low Weighted-Consensus item is flagged as fragile (pseudo-consensus).
- Weighted Consensus level and the active threshold are displayed per section.

**Reconciliation (FR-45):** In v1 the **pass/fail decision rule is consent / reasoned-objection with one-person-one-vote** (FR-45), not a bare threshold. The Σ(approval × weight)/Σ(weight) computation and the configurable threshold above are retained as a **pseudo-consensus / fragility signal** and as the **deferred explicit-weighting seam** (evidence-quality and relevance weighting are post-v1); they do not by themselves ratify a region. The same reconciliation applies to FR-17's "apply at/above threshold" wording.

#### FR-45: Convergence decision rule (consent model)
The rule that decides when a change is ratified/applied is a **consent / reasoned-objection** model, reconciling the Weighted Consensus text of FR-16:
1. **Authority is the outcome, not a person's permission.** The system ratifies/applies a change when the decision rule passes; no individual holds unilateral "lock-in" authority to ratify or block (distinct from FR-9's intent-lock, which fixes a proposal's *meaning*, not its adoption). Any owner override is itself a **recorded, vote-equivalent act**, never a silent bypass.
2. **Eligibility is source-inherited and fail-closed.** Who may vote on a region is inherited from the contributed source's access (the source-inherited ACL, FR-26), not granted by whoever installed the instance (FR-38). An empty/unknown roster fails closed — nothing passes.
3. **Weight is one-person-one-vote (1p1v) by default.** No vote outweighs another by role, rank, or seniority. Role/explicit weighting is deferred to a later version (the door stays open via FR-16's Σ(approval × weight) seam; not enabled in v1). Preference *intensity* via Vote Budget (FR-15) is retained.
4. **The decision is consent, not a bare majority.** A region settles when there is **no unresolved reasoned objection** — not when a numeric threshold is crossed. A reasoned objection is first-class and blocks until addressed or overruled through a defined escalation, and is **preserved in the Provenance DAG as dissent even when overruled**. Deadlock fallback = a **2/3 supermajority within quorum**.
5. **Lazy-consensus applies to change-proposals only.** Silence counts as approval only after the lazy-consensus window (Session Config; default 12h) and is **suppressed during a Clock-Freeze** (FR-36; consistent with "silence during freeze ≠ approval"). A region's **first** Ratification (FR-44) always requires at least one affirmative action — never pure silence.
6. **Quorum and rule parameters are pinned at round-open.** A minimum participation floor (quorum) and the decision-rule parameters are pinned when a vote round opens, for auditability and reproducibility (architecture D6).
**Consequences (testable):**
- A change is ratified/applied only when the decision rule passes; no single Member can unilaterally force or block ratification, and any override is recorded as a vote-equivalent act in the Provenance DAG.
- Vote eligibility for a region is computed from the source-inherited ACL (FR-26); an empty/unknown roster passes nothing (fail-closed).
- In v1 every eligible Member's vote carries equal weight (1p1v); no role/rank weighting is applied.
- A region cannot settle while an unresolved reasoned objection stands; an overruled objection remains recorded as dissent and is reachable via decision archaeology (FR-21).
- On deadlock, a 2/3 supermajority within quorum resolves the region.
- Lazy-consensus lapses to approval only for change-proposals, only after the window, and never during a Clock-Freeze; the first Ratification of a region is never reached by silence alone.
- Quorum and the decision-rule parameters in effect for a round are pinned at round-open and recorded, so the outcome is reproducible (NFR-4).

### 4.6 Convergence State Machine

**Description:** The lifecycle of each Comment/Proposal through a Round: agreed items apply, disputed items carry over, and silence becomes approval **only after a confirmed opportunity to respond** (Lazy Consensus + delivery-confirmed notification). Convergence is partial — agreed work advances without waiting for unanimity. Realizes UJ-1, UJ-2.

**Functional Requirements:**

#### FR-17: Partial convergence — apply agreed, carry over disputed
At the close of a Convergence Round, the system applies agreed Change Proposals and carries over disputed ones.
**Consequences (testable):**
- An agreed Change Proposal (Weighted Consensus at or above the Session Config threshold, default 75%) is applied to the Artifact.
- A disputed item (below threshold) is not applied and is queued as Carry-Over to the next Round.
- The system reports, at all times, what is agreed, what is disputed, and what will apply this Round.

#### FR-18: Lazy consensus (opportunity-based)
A Member's silence on an item counts as approval **only after that Member's opportunity to respond is exhausted** — the item was delivered to them with a confirmed Delivery Receipt (FR-33) and an active-window elapsed with no objection. The wall-clock window (Session Config, default 12 hours) is a **backstop**, not the primary trigger.
**Consequences (testable):**
- An item is lazy-approved on behalf of a Member only when (a) at least one Member has actively approved it (positive quorum) and (b) that Member's Opportunity Exhaustion holds: a confirmed Delivery Receipt plus an elapsed active-window with no objection.
- If the backstop window fires while delivery to a Member is **unconfirmed**, the item is **deferred / escalated for human attention — never lazy-passed** for that Member (silence without a confirmed opportunity is not approval).
- Only an active dispute/reject blocks an item from the agreed set; a dispute recorded before the lazy-approval is finalized cancels it.
- The backstop window is set in Session Config (default 12 hours) and can be changed during the session; the active configuration is recorded in the Provenance DAG.

#### FR-19: Reopen for localized re-divergence
A Member can reopen an applied or agreed section when new information arrives, scoped to that section.
**Consequences (testable):**
- Reopening creates a new Round scoped to the reopened section, not the whole Artifact.
- The reopen event and its trigger are recorded in the Provenance DAG.

#### FR-32: Section ratification and document milestone
The system marks a section as **Section Ratification** when all its Change Proposals are agreed/applied with no open disputes, and marks the Artifact **Ratified** at the **Document Milestone** when all sections are ratified.
**Consequences (testable):**
- A section reaches Section Ratification only when it has no `disputed` or `carry-over` items outstanding.
- Reopening a ratified section (FR-19) returns it to an unratified state and removes the Document Milestone until re-ratified.
- The Artifact's Ratified state (Document Milestone) is the condition SM-2 measures, and ratification/un-ratification events are recorded in the Provenance DAG.

#### FR-33: Delivery-confirmed notification of pending items
The system notifies each Member of items awaiting their response and records a confirmed **Delivery Receipt** when an item has been delivered and the Member is aware of it. This is the substrate Lazy Consensus (FR-18) depends on for Opportunity Exhaustion. (The per-Member "While You Slept" async recap is the UX surface that elaborates this notification.)
**Consequences (testable):**
- A pending item (e.g., a Change Proposal a Member has not yet voted on) generates a notification to the affected Member.
- A Delivery Receipt is recorded as an append-only fact when delivery is confirmed (delivered + seen/acknowledged), distinct from mere presence/online status.
- Lazy Consensus (FR-18) consumes confirmed Delivery Receipts to determine Opportunity Exhaustion; absence of a confirmed receipt prevents lazy-approval for that Member (the item defers/escalates instead).
- Delivery Receipts and notification events are recorded in the Provenance DAG.

#### FR-44: Region maturity and ratification
Each region (a span/section of the Artifact) has a **maturity**: `cold` (provisional) or `settled`. A `cold`/provisional region accepts direct edits and AI generation; a region becomes `settled` only through an explicit **Ratification** act (`RegionRatified`). Once `settled`, any change — hand-edit or generation — is routed to a change-proposal → vote rather than applied in place. Ratification is the deliberate convergence "lock-in" act; maturity is **derived from recorded events**, not a hidden setting. Refines FR-32: the ratification *trigger* becomes an explicit act, and no-open-disputes becomes a precondition rather than the trigger.
**Consequences (testable):**
- A region's maturity (`cold` | `settled`) is computed from the recorded event history, not stored as a mutable hidden flag.
- While `cold`/provisional, edits and AI generation (FR-43) apply directly to the region.
- A region becomes `settled` only on a recorded `RegionRatified` act; the absence of open disputes is a precondition but does not by itself settle the region.
- After a region is `settled`, any subsequent hand-edit or generation is routed to a change-proposal → vote (FR-13/FR-16/FR-45), never applied silently.
- Reopening a settled region (FR-19) returns it to `cold` and is recorded in the Provenance DAG.

### 4.7 Provenance DAG

**Description:** Every event is recorded in an immutable, append-only **Provenance DAG** — enabling decision archaeology ("why is this the way it is?"). Includes **Ignored Warnings**: when a Member proceeds past a flagged concern, the record notes it without coercion ("the AI does not judge; the record speaks"). The Provenance Tracker is always on. The UX surface for FR-20/FR-21 is a first-class Provenance DAG canvas view (pan/zoom/time-scrub) for decision-archaeology navigation. Realizes UJ-1, UJ-2.

**Functional Requirements:**

#### FR-20: Record all convergence events immutably
The system records every Comment, Clarification, Change Proposal, Variant, Vote, application, Carry-Over, and reopen as immutable nodes/edges in the Provenance DAG.
**Consequences (testable):**
- Recorded events are append-only; no event can be edited or deleted in place.
- Each event links to its causal predecessors (e.g., applied change → proposal → comment).

#### FR-21: Decision archaeology traversal
A Member can trace any ratified change back through its full causal chain.
**Consequences (testable):**
- From any applied change, a Member can reach the originating Comments, Variants, evidence, and Votes.
- Traversal works for any historical decision in the session.
- A reasoned objection that was **overruled** is preserved verbatim and reachable here, linked to the ratification that overruled it (FR-45); the dissent lineage (`ReasonedObjection` → `ObjectionResolved`) is recorded as immutable facts and replays byte-identically — overruled is never silently folded away (architecture D52, note added 2026-06-22).

#### FR-22: Record ignored warnings
When a Member proceeds past a system-flagged concern, the system records an **Ignored Warning**.
**Consequences (testable):**
- The flagged concern, the proceeding Member, and the timestamp are recorded.
- The Ignored Warning does not block the Member's action (record, not gate).

#### FR-31: Preserve and export the Provenance DAG
The system can preserve and export the Provenance DAG for audit and post-analysis.
**Consequences (testable):**
- The full DAG for an Artifact can be exported in a machine-readable form without loss of causal links.
- An export reproduces the apply/carry-over/lazy-approve transitions (supports NFR-4).
- Export preserves attribution (Members, Agents, evidence references) for audit.

### 4.8 Context Curator (minimal)

**Description:** The Agent that assembles the right context — per-Member expertise, shared project knowledge, and relevance to the change at hand — so suggestions land on target (suggestion quality = context quality; this gates the product's viability). MVP ships a minimal Curator focused on relevance scoping and Source Grounding; richer individual-context modeling is deferred. Realizes UJ-2 (relevance signal for Weighted Consensus).

**Functional Requirements:**

#### FR-23: Assemble relevance-scoped context for proposals
The Context Curator can assemble the shared and relevance-scoped context the Synthesizer needs to generate on-target proposals.
**Consequences (testable):**
- Context provided to the Synthesizer is rooted in the Artifact's source references; fabricated context is excluded.
- The Curator supplies a relevance signal usable by Weighted Consensus (FR-16). `[ASSUMPTION: MVP relevance signal may be coarse (e.g., section/topic match), refined post-MVP.]`

#### FR-24: Maintain the individual/shared boundary as a permission boundary
The Context Curator respects the access boundary inherited from the Artifact's source (FR-26) when assembling context.
**Consequences (testable):**
- Context a Member is not entitled to (per source ACLs) is never surfaced to them via suggestions.

### 4.9 BMAD Adapter & Local Daemon

**Description:** The MVP **Adapter** imports BMAD workflow outputs as Artifacts. The **Local Daemon** performs context acquisition (reading bash output, URLs, git repositories) and model routing within the team's trust boundary — cheap models for acquisition, frontier models for digestion. The split follows task type, not phase. Realizes UJ-1.

**Functional Requirements:**

#### FR-25: Import BMAD outputs via the adapter
The BMAD Adapter can convert a BMAD workflow output into an Artifact.
**Consequences (testable):**
- Supported BMAD output formats import without manual reformatting.
- The Adapter preserves the source reference for Source Grounding and access inheritance.

#### FR-26: Source-inherited access boundaries
The system inherits access control from the configured input source (URL / git repository) rather than defining its own.
**Consequences (testable):**
- A Member without access to the source (per its ACL) cannot view the corresponding Artifact content or Comments.
- Access decisions are recorded with the relevant events.

#### FR-27: Context acquisition via the local daemon
The Local Daemon can acquire context from bash output, URLs, and git repositories.
**Consequences (testable):**
- Acquired context is attributable to a source for Source Grounding.
- Acquisition runs within the team's trust boundary (does not export sensitive context externally in self-hosted deployments).

#### FR-28: Intelligence-tiered model routing
The system routes acquisition tasks to cheap models and digestion tasks to frontier models.
**Consequences (testable):**
- Mechanical acquisition (e.g., reading a repo) uses a cheap model/path.
- Synthesis/judgment (proposal generation, conflict mediation) uses a frontier model.
- Routing is by task type, independent of diverge/converge phase.
- Each model invocation's cost/usage (tokens, model id, price) is recorded as an append-only provenance fact; cost-aware routing reads recorded cost, and per-session cost is auditable (architecture D28).

### 4.10 Grounding Verification & Lifecycle

**Description:** Source Grounding is not a one-time AI claim — it is kept honest by the team. Members verify the input resources behind proposals; a Member can flag a resource as deprecated, which triggers a replacement-and-consensus flow; and new information surfaced in discussion (via Comments) is captured as additional grounding traces. This keeps the evidence base trustworthy over time and is the human-in-the-loop backbone of the trust philosophy. Realizes UJ-2.

**Functional Requirements:**

#### FR-29: Member verification and deprecation of grounding resources
A Member can verify or flag-as-deprecated an input resource used as Source Grounding; flagging deprecation requires proposing a replacement, which the team is notified of and must agree to, with the consensus recorded.
**Consequences (testable):**
- A Member can mark a grounding resource as verified or deprecated.
- Flagging a resource deprecated requires the flagging Member to point to a replacement resource.
- The rest of the team is notified of the proposed replacement and the replacement is adopted only on agreement (reusing the consensus mechanism).
- The deprecation, the replacement, and the resulting consensus are recorded in the Provenance DAG.
- Proposals depending on a deprecated, not-yet-replaced resource are flagged until the replacement is agreed.

#### FR-30: Capture new information surfaced in comments as grounding traces
The system can collect information surfaced during discussion (in Comments) and record it as new grounding traces linked to the relevant proposals.
**Consequences (testable):**
- Information introduced in a Comment can be promoted to a grounding trace with attribution to its originating Comment/Member.
- New grounding traces are linked to the Change Proposals/Artifact spans they support and recorded in the Provenance DAG.

### 4.11 Session Control & Configuration

**Description:** A per-session control surface where a Member views and manages the session's operating parameters in one place: the convergence rules (consensus threshold, Vote Budget, Lazy-Consensus backstop window), convergence-automation pause/resume, the input & source set, and cost/model visibility. The convergence rules are the **Session Config** — the Constitution's first instance (D33) — so rule edits are recorded as amendments. This surface is an **operations console, not a governance console**: Constitution amendment history, section reopen controls, and relevance/weighting are surfaced where they live (the Provenance DAG and section headers), not here. Realizes UJ-1, UJ-3.

**Functional Requirements:**

#### FR-35: View and manage session configuration
A Member can view and edit the Session Config and related session controls from a dedicated per-session control surface.
**Consequences (testable):**
- The surface presents the active Session Config — consensus threshold (default 75%), Vote Budget (default 5), Lazy-Consensus backstop window (default 12h) — read from the **same** configuration the convergence math uses (no parallel copy).
- Edits to the threshold, Vote Budget, or window take effect from the **next** Convergence Round; the currently-open Round is pinned and unaffected (FR-15/16/18; architecture D6).
- Configuration changes are recorded as amendments in the Provenance DAG (Constitution-as-data; FR-16, architecture D33).
- The surface exposes convergence-automation control (FR-36), the input & source set (FR-37), and per-session cost as a recorded fact (FR-28).

#### FR-36: Pause and resume convergence automation
A Member can pause and resume the session's automatic, time-driven convergence advancement — a **Clock-Freeze** that suspends time-driven progression without blocking manual actions.
**Consequences (testable):**
- While paused, no item is lazy-approved by elapsed time and no Round auto-closes on the backstop timer; Members can still comment, vote, and open/close/apply Rounds manually.
- A Member's Opportunity Exhaustion active-window (FR-18) does **not** elapse while automation is paused — silence during a pause never becomes approval.
- A pause defaults to a time-boxed freeze (default 2 hours) after which automation auto-resumes; a Member may resume earlier or extend.
- Pause and resume are recorded as append-only facts in the Provenance DAG; lazy-approve transitions remain reproducible from the recorded events (supports NFR-4).

#### FR-37: Manage the session input & source set
A Member can manage the session's inputs and acquisition sources from one surface: the Artifact and its versions, and the context-acquisition sources the Local Daemon is permitted to read.
**Consequences (testable):**
- The configured source set bounds what the Local Daemon may acquire for the session (FR-27); a source absent from the set is not acquired.
- Re-importing the Artifact's source creates a new Artifact version, not a silent overwrite (FR-1, FR-25).
- Source-inherited access control (FR-26) is shown per input and is **not** editable in IdeaPot — access is inherited from the source, never redefined here.
- Changes to the input/source set are recorded in the Provenance DAG.

### 4.12 Onboarding & Instance Setup

**Description:** A one-off, first-run **Onboarding** wizard — re-runnable as a **Setup & Health** view — that initializes the IdeaPot instance (and its first Local Daemon) so the convergence engine can run: instance basics, LLM providers, acquisition credentials, host document access, and available MCP servers/skills, each with connectivity/init checks. It configures **infrastructure only and confers no governance authority** — the operator who runs it gains no admin/owner role; the rules remain team-converged (architecture D33.f, no implicit owner). Secrets entered here live in the **Secret Store**, never the Provenance DAG. This is distinct from the deferred member-facing onboarding tutor (§6.2). Supports UJ-1 (Daniel can import only once the instance is set up).

**Functional Requirements:**

#### FR-38: First-run onboarding and re-runnable Setup & Health view
An operator can initialize the instance through a guided one-off wizard that is re-runnable as a Setup & Health view; it sets up infrastructure and confers no governance authority.
**Consequences (testable):**
- The wizard covers instance basics (identity/OIDC, database, signing-key custody), LLM providers, acquisition credentials, host volume mounts, and MCP/skills, then a health summary.
- Re-running it shows the current configuration and live init-check status, and **never grants the runner an admin/owner role or any governance privilege** (architecture D33.f; no implicit owner).
- Non-secret configuration (which providers/servers/mounts are configured) is recorded as auditable instance-config facts; **secrets are never recorded in the Provenance DAG**.
- Additional Local Daemons enroll via a per-machine flow, not the full wizard.

#### FR-39: LLM provider configuration and connectivity checks
An operator can configure LLM providers (API keys, cheap/frontier tier assignment) and run init/connectivity checks.
**Consequences (testable):**
- Provider API keys are stored in the Secret Store and are **never** written to the Provenance DAG (architecture D14/D24); a key field is write-only (never echoed back).
- Each provider has a **non-billable** connectivity check (e.g., a model-list/health endpoint, not a billed completion) reporting an honest **reachable / unreachable / skipped** status.
- Tier assignment feeds intelligence-tiered routing (FR-28); an unreachable/misconfigured provider degrades gracefully (NFR-5) — it does not fabricate.

#### FR-40: Acquisition credentials (git auth / PAT)
An operator can configure the git authentication / personal access tokens the Local Daemon uses for context acquisition.
**Consequences (testable):**
- Git credentials / PATs are stored in the Secret Store, never the Provenance DAG.
- A credential has an auth check (e.g., an authenticated `ls-remote`) reporting reachable / unreachable / skipped.
- Access to acquired content remains **source-inherited** (FR-26) — credentials enable acquisition; they do not widen any Member's access.

#### FR-41: Host volume mounts for local document access
An operator can grant the Local Daemon **read-only** access to host paths so it can read local documents as context.
**Consequences (testable):**
- Mounted paths form an explicit **read-only allowlist**; the daemon cannot read outside them (fail-closed; path-escape guarded).
- A mounted path is bounded by the daemon's capability manifest and is selectable into a session's Input & Source Set (FR-37); content is acquirable only on the intersection of both.
- A mount check reports whether each path is accessible (reachable / unreachable / skipped).

#### FR-42: MCP servers and skills registry
An operator can register MCP servers and skills that the application makes available to Agents.
**Consequences (testable):**
- The wizard registers/configures MCP servers and skills as versioned instance configuration; registration is recorded (non-secret); any credentials go to the Secret Store.
- **v1 registers and surfaces availability; Agent invocation of MCP tools/skills during convergence is a forward-compat seam (deferred).** A registered-but-unused server/skill is shown honestly as available, not active.
- When invocation is later activated, a tool/skill result is treated as a **machine-asserted** utterance (no manufactured certainty), capability-gated and sanitized like other untrusted input (architecture D2/D8/D14/D35/D41).

### 4.13 Real-Time Collaboration & Presence

**Description:** Multiplayer co-presence on the shared Artifact: Members see who is present and where, and concurrent edits to the same region are reconciled without data loss. Presence is shown honestly — it decays — and is never part of the durable record. Extends the real-time multiplayer of FR-3 with presence states and non-destructive conflict resolution. Realizes UJ-1, UJ-3.

**Functional Requirements:**

#### FR-46: Real-time collaboration and presence
Members see co-presence on the shared document — who is present and where (region-level in v1) — with distinct, honest presence states, and concurrent edits to the same region are resolved non-destructively.
**Consequences (testable):**
- Presence exposes distinct states — **viewing, active (editing/drafting), AI-generating-on-behalf-of a Member, away, and stale/gone** — at region granularity (v1).
- Presence **decays honestly**: a Member who goes silent is shown as *away* then *gone*, never falsely "present."
- Presence and cursor data are **ephemeral** and are **never written to the Provenance DAG** (NFR-7; contrast Delivery Receipt, FR-33).
- Concurrent edits to the same region use **optimistic concurrency with non-destructive conflict resolution**: the losing edit is **preserved and shown side-by-side**, never silently overwritten.
- A soft **"X is editing here"** indicator surfaces in-progress work to prevent most collisions.
- *(Deferred to v1.1: pixel-level live cursors.)*

## 5. Non-Goals (Explicit)

- **No AI delegate / representation.** The system never decides on a Member's behalf. `[NON-GOAL]` Auto-approving or auto-voting as a proxy for a human.
- **No hyper-reactive editing.** The Artifact does not change on every comment; collect → clarify → batch only.
- **No mandatory section owners / approval gates by rank.** Avoids becoming a team-politics vector; relevance and evidence-weighting replace hard owner gates.
- **No unanimity gate.** Convergence is partial; the product is not a PR that blocks until everyone approves.
- **Not a general real-time co-authoring tool.** IdeaPot is for convergence/decision, not freeform document writing.
- **Not large-population public deliberation.** Bounded teams on a single Artifact, not crowds on opinions.

## 6. MVP Scope

### 6.1 In Scope

- Document & Comment Canvas with real-time multiplayer commenting (FR-1–FR-3).
- Rich-markdown and diagram rendering across the document body, Change Proposals, Variants, and Comments via a single Shared Renderer, with sanitized, no-script output (FR-34).
- Async Clarification Loop with blast-radius inference (FR-4–FR-6).
- Batch Convergence with Source-Grounded, intent-faithful Change Proposals (FR-7–FR-9).
- Variant comparison and fact-grounded conflict mediation (FR-10–FR-12).
- Voting on Change Proposals and Variants with finite Vote Budget and Weighted Consensus (FR-13–FR-16).
- Convergence state machine: partial convergence, opportunity-based Lazy Consensus with delivery-confirmed notification, localized reopen, section ratification + document milestone (FR-17–FR-19, FR-32, FR-33).
- Immutable Provenance DAG with decision archaeology, Ignored Warnings, and audit/post-analysis export (FR-20–FR-22, FR-31).
- Minimal Context Curator: relevance scoping + Source Grounding + access boundary (FR-23–FR-24).
- BMAD Adapter + Local Daemon: import, source-inherited access, context acquisition, tiered model routing (FR-25–FR-28).
- Grounding verification & lifecycle: member verification, deprecation→replacement consensus, comment-sourced grounding traces (FR-29–FR-30).
- Session Config: configurable consensus threshold (75%), Lazy-Consensus window (12h), Vote Budget (5/Round).
- Session Control & Configuration surface: unified per-session control for the convergence rules, convergence-automation pause/resume (Clock-Freeze), the input & source set, and cost/model visibility (FR-35–FR-37).
- Onboarding & Instance Setup: a first-run wizard (re-runnable as Setup & Health) for instance basics, LLM providers + non-billable connectivity checks, acquisition credentials (git/PAT), read-only host volume mounts, and MCP/skills registration — infrastructure-only, no governance authority; secrets in the Secret Store only (FR-38–FR-42). MCP/skill **registration** ships v1; Agent **invocation** is a deferred seam.
- Comment-as-prompt generation: `@ai`/`/draft` in a Comment populates the target region as a distinct, AI-marked Prompt card recorded as a generation event (FR-43).
- Explicit region ratification: `cold`/`settled` maturity with an explicit `RegionRatified` act; post-settle changes route to a change-proposal → vote (FR-44).
- Consent-based convergence decision rule: source-inherited fail-closed eligibility, one-person-one-vote, settle on no-unresolved-reasoned-objection with preserved dissent, 2/3-supermajority deadlock fallback (FR-45).
- Real-time presence + non-destructive optimistic conflict resolution: honest, decaying region-level presence (ephemeral, never in the ledger) with side-by-side conflict preservation (FR-46, NFR-7).

### 6.2 Out of Scope for MVP

- **Devil's Advocate Agent** (divergence stimulation) — v2; core loop must earn trust first.
- **Refuter Agent pre-presentation gate** (adversarial review before humans see proposals) — v2. `[NOTE FOR PM: high quality-leverage; revisit early in v2.]`
- **Self-amending Constitution & Constitution Guardian** (team-converged, self-governing guardrails) — v2. **The v1 forward-compat seam ships now**: policy is data (the Session Config is the Constitution's first instance) and Session Config changes are recorded as amendments in the Provenance DAG (FR-16), so the self-amending governance is additive later, not a rewrite (architecture D33).
- **Autonomous Session Master** (at-will mode-switching with time circuit-breaker) — v2; MVP uses Member-opened Rounds plus a **minimal lifecycle driver** for backstop timers (architecture session_director). Full autonomy is deferred.
- **Decision-quality analytics over time** — v2+; requires accumulated provenance.
- **Non-BMAD adapters** (RFC/ADR/policy/design docs) — v2+; engine is artifact-agnostic but BMAD ships first.
- **Member-facing onboarding tutor**, rich individual-context modeling, advanced governance configurability — later. (Distinct from the operator-facing **Onboarding & Instance Setup** wizard, which ships v1 — §4.12, FR-38–FR-42.)
- **Agent invocation of MCP tools / skills during convergence** — v2; v1 **registers and surfaces availability** (the `McpClientPort` + skills-registry seam, with machine-asserted/redaction/sanitization treatment, ship now), but Agents do not yet execute MCP tools/skills in the convergence loop (architecture D41). Additive when activated.
- **Heterogeneous-model MoE panels** beyond the acquisition/digestion split — v2 (pairs with Refuter).
- **Role / explicit vote weighting** — v1 is one-person-one-vote; evidence-quality and relevance weighting (the FR-16 Σ-weight seam) ship later, not v1 (FR-45).
- **Pixel-level live cursors** — v1.1; v1 presence is region-level (FR-46).
- **Auto-inferred region maturity** — v1 settles a region only by an explicit Ratification act; automatically inferring maturity is deferred (FR-44).

## 7. Success Metrics

**Primary**
- **SM-1 — Trust retention (existential).** Share of sessions where the team keeps AI suggestions enabled (does not mute/disable and revert to manual) through ratification. Validates FR-8, FR-12, FR-23. `[ASSUMPTION: target set after a baseline; directionally, near-zero disable rate.]`
- **SM-2 — End-to-end convergence inside IdeaPot.** A real team takes ≥1 Artifact from import → **Ratified** (Document Milestone, FR-32) with zero Confluence/Teams round-trips. Validates FR-1, FR-7, FR-17, FR-32.

**Secondary**
- **SM-3 — Time-to-consensus reduction** vs. the manual baseline (fewer/shorter rounds). Validates FR-4–FR-9, FR-17. `[ASSUMPTION: target vs. measured manual baseline.]`
- **SM-4 — Provenance completeness.** Every ratified change is traceable to its originating comments, evidence, and votes. Validates FR-20–FR-21.
- **SM-5 — Anti-capture in practice.** ≥1 recorded case where evidence-weighting changes an outcome a headcount/rank process would have decided differently. Validates FR-16.

**Counter-metrics (do not optimize)**
- **SM-C1 — Suggestion volume.** Do not maximize number of Change Proposals; high volume at the cost of grounding/trust is failure. Counterbalances SM-3 (speed must not be bought with churn).
- **SM-C2 — Apply rate.** Do not maximize the share of proposals applied; auto-applying to look productive erodes trust. Counterbalances SM-2.

## Why Now

The industry signal in 2025–2026 is a measurable shift "from generating to deciding": AI-assisted teams merge dramatically more changes but spend far longer reviewing them (e.g., reported ~98% more merged PRs with review time up ~91%). As generation gets cheap, *convergence* becomes the bottleneck. No incumbent owns AI-artifact convergence: doc suites summarize comments rather than closing a regeneration loop; agentic IDEs orchestrate multi-agent work but only over code; deliberation tools converge opinions, not iterating artifacts; ADR tooling logs decisions statically. The timing for a convergence engine — wedged on BMAD outputs — is now.

**Verified (2026-06-21 domain research — full report: `research/domain-ideapot-competitive-differentiation-in-ai-native-document-convergence-tools-research-2026-06-21.md`; differentiation thesis: §1.5).** Two tailwinds harden "why now": (1) the bottleneck is now *measured* — Faros AI's 2025 "AI Productivity Paradox" report (10,000+ developers, 1,255 teams) finds high-AI teams merge ~98% more PRs but review time rises ~90%; developers spend 11.4 hrs/week reviewing AI output vs. 9.8 writing, and 96% do not trust AI accuracy — generation empirically outpaces convergence; (2) **EU AI Act audit-trail enforcement in 2026** (Article 12 clarified; member-state supervisory reviews begin Q3 2026) makes immutable, tamper-evident decision logs a *regulatory requirement* for auditable AI — turning IdeaPot's Provenance DAG from a product feature into a compliance asset that cloud-only incumbents cannot retrofit. The convergence whitespace is confirmed unclaimed as of June 2026: a targeted competitor search surfaced only PRD/RFC *template* pipelines and AI *PRD generators* (generation tools), no convergence engine with voting + provenance. (Primary sources: addendum §E; Faros AI Productivity Paradox; EU AI Office Article 12 guidance; competitor survey — URLs in the research report.)

## Cross-Cutting NFRs

- **NFR-1 — Real-time responsiveness.** Multiplayer comment propagation is soft-real-time. `[ASSUMPTION: sub-second to few-second acceptable for MVP.]`
- **NFR-2 — Provenance integrity.** The Provenance DAG is append-only and tamper-evident; no in-place edits or deletes (supports FR-20). Tamper-evidence is cryptographic: a hash-chain plus signed checkpoints with periodic external anchoring (architecture D7).
- **NFR-3 — Observability.** Convergence state (agreed/disputed/clarifying counts, Weighted Consensus per section) is inspectable at any time (supports FR-17, FR-16). **Quantified (2026-06-22):** inspection reads a materialized projection (not a live fold) at **P95 ≤ 200 ms**; every response carries an `as-of` ledger-sequence watermark and is labeled **STALE** — never served as current — when the projection lags beyond threshold (architecture D49). A stale read served as current would manufacture certainty (contra NFR-2 / epistemic conservation).
- **NFR-4 — Determinism of state transitions.** Apply/carry-over/lazy-approve transitions are reproducible from the recorded events. Replay from the recorded fact ledger is byte-identical and CI-gated (architecture D1/D3/D11/D13); model outputs are replayed from their recorded values, never re-invoked.
- **NFR-5 — Graceful degradation.** No silent failure: every dependency degrades **visibly**, with honesty over hallucination (trust > availability). Defined degraded behavior + observable user signal per dependency:
  - **LLM provider down** — record Comments/Votes and queue work; **no proposals fabricated**; surface a "generation unavailable — provider unreachable" banner with the affected provider's status (FR-39).
  - **MCP server unreachable** — the server is shown as **registered-but-unavailable** (not active); convergence proceeds without it; no manufactured tool result (FR-42).
  - **Host volume mount absent** — local-document acquisition for that path fails closed; the source is shown **unavailable** in the Input & Source Set rather than returning empty/partial content silently (FR-41, FR-37).
  - **Local Daemon offline** — acquisition and model routing pause; the session shows a **daemon-offline** state; Members can still read, comment, and vote on already-loaded content; no acquisition is faked (FR-27).
  - **Real-time transport down** — the client shows a **reconnecting / offline** indicator and renders presence as *stale/gone*; edits/comments are buffered locally and reconciled on reconnect (FR-46, NFR-7); nothing is shown as falsely live.
- **NFR-6 — Accessibility (regulated-bones).** The web surface is keyboard-complete, including the Provenance DAG canvas (pan/zoom/time-scrub); load-bearing text and the epistemic-tier badges meet WCAG AA contrast; `prefers-reduced-motion` is honored; ARIA live regions announce real-time projection deltas and presence; **epistemic tier and consensus state are never encoded by color alone** (a redundant icon/label/shape always accompanies the color); the Provenance DAG and embedded diagrams carry a text-alternative. **Target: WCAG 2.1 AA**, enforced by an **automated accessibility gate = 0 violations on key flows** (CI-gated). **Generative/async obligations:** AI-inserted content is announced via an ARIA live region; focus is managed when a block is replaced; the "✦ AI draft" marker (FR-43) carries a **non-color accessible name** (its meaning is never conveyed by color alone). **Presence-announcement floor:** announce only **capability-changing** transitions — join/leave debounced-polite, a conflict assertive; cursor/viewing movements are silent (FR-46, NFR-7). Posture: v1 ships as an internal tool but is built toward the consumer/regulated target.
- **NFR-7 — Real-time propagation performance.** Comment/vote propagation to connected peers is P95 ≤ 500 ms (P99 ≤ 1 s); vote-result propagation P95 ≤ 750 ms; reconnect catch-up P95 ≤ 2 s. Capacity targets: ~50 concurrent active editors per session (100 degraded-but-correct), ~100 read-only observers per session, ~500 live connections per server instance. Every latency target holds **only with correctness counter-metrics**: dropped-event rate < 0.1% and **zero presence leakage into the durable Provenance DAG** (supports FR-46, FR-3; NFR-2). Quantifies the soft-real-time intent of NFR-1.

## Constraints and Guardrails

### Safety
- **No hallucinated proposals.** A Change Proposal or mediation without Source Grounding is not emitted (FR-8, FR-12). Silence over hallucination.
- **Intent fidelity.** Proposals reflect confirmed Member intent; no unilateral scope expansion (FR-8, FR-9).

### Privacy
- **Source-inherited access.** Access control is inherited from the input source's ACLs; the system does not widen exposure (FR-26, FR-24).
- **Trust-boundary processing.** In self-hosted deployments, sensitive context acquired by the Local Daemon stays within the team boundary (FR-27).
- **Secret custody.** LLM provider API keys, git PATs, and signing keys live in the Secret Store (OS-keyring / age-encrypted file / KMS); **secrets are never written to the Provenance DAG** (FR-39/40; architecture D14/D24). Host volume mounts are **read-only** and fail-closed (FR-41).

### Cost
- **Intelligence-tiered routing.** Cheap models for acquisition, frontier for digestion (FR-28). The per-Round cost ceiling is a Session Config knob surfaced in the Session Control & Configuration view (FR-35); when an open Round's projected cost crosses it, convergence automation pauses and a flag is raised rather than fabricating or silently overspending (NFR-5; architecture D28). `[ASSUMPTION: economics validated against real usage.]`
- **Cost as a recorded fact.** Per-invocation model cost/usage is recorded in the Provenance DAG and drives cost-aware routing (FR-28; architecture D28).
- **Batching over per-keystroke.** Convergence runs in batches to bound model invocations (FR-7).

### Evidence, Fairness & Transparency
- **Symmetric evidence standard.** The same Source Grounding standard applies to Member claims and Agent proposals alike; unfounded repetition is attenuated regardless of rank (FR-16, FR-29). Power is neutralized by structure, not policy.
- **Quant + qual dual track.** Qualitative signal (tone, rationale, context) is preserved as narrative and never forced into a score; the system does not collapse irreducibly qualitative input into numbers just to vote on it.
- **Transparency-as-defense.** All Comment Threads are visible to all Members (within source ACLs); observability, not secrecy, is the integrity mechanism against gaming (FR-2, FR-20).

## Integration and Dependencies

- **BMAD-method outputs** — the MVP Adapter's input (FR-25).
- **Git repositories / URLs / wikis** — context sources and the basis for source-inherited access (FR-26, FR-27).
- **LLM providers** — cheap (acquisition) and frontier (digestion) model tiers (FR-28). `[ASSUMPTION: provider-agnostic via a routing layer; specific providers chosen in architecture.]`
- **Web client ↔ Local Daemon bridge** — authenticated channel between the multiplayer UI and the local-side daemon. `[ASSUMPTION: transport/auth specified in architecture; self-hosted runs both inside the trust boundary.]`

## Platform

Hybrid. A **web multiplayer convergence UI** (where Members comment, see proposals/variants, vote, and watch consensus) backed by a **Local Daemon** (context acquisition, model routing, BMAD execution) running inside the team's trust boundary. Deployment targets an open-source core with a commercial hosted tier and a self-hosted option. `[ASSUMPTION: detailed deployment topology in architecture.]`

## Data Governance (light)

- **Residency via self-hosting.** Sensitive Artifacts and acquired context can remain within the team's infrastructure (self-hosted).
- **Retention and export of provenance.** The Provenance DAG is the system of record for decisions and **must be preservable and exportable** for audit and post-analysis (FR-31). `[ASSUMPTION: retained for the life of the Artifact; export format defined in architecture.]`

## 8. Open Questions

*Resolved during discovery (2026-06-20), retained for traceability:*

1. ~~Lazy Consensus window~~ → **default 12 hours**, Session Config (FR-18; aligned with the FR-45 consent-model change-proposal window per the 2026-06-21 user ruling). RESOLVED.
2. ~~agreed/disputed threshold~~ → **default 75%**, dynamically settable in Session Config (FR-16, FR-17). RESOLVED.
3. ~~Vote Budget sizing/reset~~ → **default 5 votes per Round, reset each Round**, configurable (FR-15). RESOLVED.
4. ~~Source Grounding sufficiency~~ → **human-in-the-loop grounding lifecycle**: member verification, deprecation→replacement consensus, comment-sourced grounding traces (FR-29, FR-30). RESOLVED (expanded scope).
6. ~~Provenance retention/export~~ → **must preserve and export** for audit/post-analysis (FR-31). RESOLVED.
7. ~~SM-1/SM-3 targets~~ → set **after baseline** measurement. RESOLVED-as-deferred.

*Resolved in architecture (2026-06-21):*

5. ~~Web↔daemon transport and auth model~~ → server-authoritative state; the daemon is an outbound capability worker over a versioned WebSocket envelope (typed capability-id, no bash-on-wire), per-device credential, OIDC for the browser (architecture D5). RESOLVED.
8. ~~Source Grounding *sufficiency bar* for FR-8~~ → two-tier grounding: a machine **verifiability floor** (the cited source resolves and actually contains the claim) plus the human lifecycle of FR-29; required grounding strength is a function of Blast Radius and trust decays on staleness (architecture D10). RESOLVED.
9. ~~Lazy-Consensus window vs. timezones~~ → redesigned as opportunity-based (delivery-confirmed Opportunity Exhaustion + positive quorum); wall-clock demoted to a backstop; unconfirmed delivery defers rather than auto-approves (FR-18, FR-33; architecture D9). RESOLVED.
10. ~~Vote Budget dynamic-change semantics~~ → Session Config is pinned at Round open (the RoundOpened event); a mid-Round change takes effect from the next Round, so already-cast votes are unaffected (architecture D6). RESOLVED.

*Further reconciled by the consent-model & real-time pass (2026-06-21):*

2. (agreed/disputed threshold) — the 75% Weighted-Consensus threshold is **no longer the pass/fail gate**; the v1 decision rule is **consent / reasoned-objection** with one-person-one-vote (FR-45). The threshold/formula is retained as a fragility / pseudo-consensus signal and the deferred explicit-weighting seam. RECONCILED → FR-45.
1. (Lazy-Consensus window) — RESOLVED (user ruling 2026-06-21): the lazy-consensus backstop is a **single knob, default 12h** (Session Config), applied consistently to FR-18 and the FR-45 change-proposal consent rule; lazy-pass is suppressed during a Clock-Freeze (FR-36). **Rationale:** 12h (~one business-day cycle) fits a team converging *quickly*; minority protection comes from **opportunity-exhaustion** (confirmed Delivery Receipt + elapsed active-window + positive quorum), not from a long window — an absent Member's delivery never confirms, so they defer/escalate regardless of window length; the window is Session-Config-tunable for fully-async teams. (An earlier Apache-async-OSS-derived 72h default was too slow for this JTBD.) The Clock-Freeze *pause* time-box (default 2h, FR-36) is a **separate, unchanged** knob. RESOLVED → FR-18/FR-45.

## 9. Assumptions Index

*Remaining assumptions (resolved decisions moved to §8 and Session Config):*

- §4.1 FR-3 — Soft-real-time multiplayer propagation (sub-second to few-second) acceptable for MVP.
- §4.2 FR-4 — The comment-clarity judgment is model-based/heuristic; the bar is refined over time, not fixed numerically.
- §4.3 FR-8 — "Intent-faithful" means no scope expansion beyond the clarified comment and confirmed Blast Radius.
- §4.8 FR-23 — MVP relevance signal may be coarse (section/topic match), refined post-MVP.
- §7 SM-1/SM-3 — Quantitative targets set after a measured manual baseline.
- Cost guardrail — Per-Round cost ceiling is a Session Config knob (FR-35; architecture D28); economics validated against real usage.
- Integration — Provider-agnostic routing layer; specific LLM providers chosen in architecture.
- Integration/Platform — Web↔daemon transport/auth **resolved in architecture** (server-authoritative + daemon capability worker over a versioned WebSocket, per-device credential, OIDC — architecture D5); deployment topology defined in architecture. Self-hosted runs both inside the trust boundary.
- Data Governance — Provenance retained for the life of the Artifact; export format defined in architecture.
