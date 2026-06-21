---
title: "Product Brief Addendum: IdeaPot"
status: final
created: 2026-06-20
updated: 2026-06-20
parent: brief.md
---

# Product Brief Addendum: IdeaPot

Depth that belongs to downstream documents (PRD, architecture), or that earned its place but does not fit the 1–2 page brief. Source: founding brainstorming session (38 ideas) + discovery research digest.

## A. Full 10-Agent Architecture (for the Architecture document)

Three layers; model routing follows task type (acquisition = cheap, digestion = frontier), not phase.

### Acquisition Layer (cheap models)

- **Acquisition Agent** — gathers raw info from bash tools / URLs / git repositories. Mechanical, low-intelligence.

### Digestion / Generation Layer (frontier models)

- **Context Curator (CORE)** — engineers 3-layer context: Individual (per-member expertise/history), Shared (project knowledge, input resources, the artifact), Relevance (whose context matters for this change). Sets the system's trust ceiling; injects the precise context slice each agent needs; blocks fabricated context; maintains the Individual/Shared split as the permission boundary.
- **Synthesizer Agent** — intent-faithful change/variant generation. Sequence: infer blast radius *before* modifying → attribute causality to the commenter → on approval, lock in "as the user wants" → record approved context + commenter. Source-grounded, no hallucination.
  - **Conflict Detector & Mediator** (built into Synthesizer) — auto-detects conflicts from inputs/resources/context; monitors whether comments resolve them; actively mediates with fact-grounded references (no fabricated context).
  - **Async Clarification Loop** — clarifies comments the moment they appear; replies to ambiguous comments promptly, iteratively, until clear; clarification is a *precondition* of entering batch convergence.
- **Devil's Advocate Agent** (separate) — stimulates human divergence: missed perspectives/counterexamples/risks, bounded budget. Purpose: refine human thinking, prevent groupthink. Budget set by default → adjusted dynamically by Session Master → team tunes via *conversation* with the Session Master.
- **Refuter Agent** (separate) — pre-presentation quality gate: attacks Synthesizer proposals with *heterogeneous* models before humans see them; bounded retry budget (no infinite loops). Purpose: verify AI suggestion quality.

### Orchestration / Judgment Layer

- **Session Master** — autonomous flow control: swaps diverge/converge modes at will; humans can *suggest* a mode change (it may defer indefinitely); a **time-based circuit-breaker** (e.g., every 4h with no change) forces a breakthrough against the agent's own deadlock. Three-tier governance: human suggests → agent judges → time breaks ties. Also the natural-language interface for governance parameters.
- **Consensus Detector** (separate from Session Master: measurer ≠ decider) — computes weighted consensus; low → controversial → flag for analytics.
- **Constitution Guardian** (separate) — independent second-pass compliance check via heterogeneous models (self-filters share blind spots); interprets the constitution, never enacts it.
- **Provenance Tracker** — immutable DAG of everything, including ignored warnings; the only agent that never goes silent.

**Enforced separation principles:** measurer ≠ decider; human-stimulator (Advocate) ≠ AI-verifier (Refuter); constitution enactment (meta-convergence) ≠ interpretation (Guardian); everything recorded by Provenance Tracker.

## B. Three Architectural Isomorphisms

```
Synchronicity:  Diverge ↔ Async   /  Converge ↔ Sync          (aligned to phase)
Model routing:  Acquisition ↔ Cheap / Digestion ↔ Frontier    (aligned to task type, phase-independent)
```

Note: the early, over-clean model (Diverge↔Cheap, Converge↔Frontier) was *corrected* — even a divergence burst is "cheap hands + expensive brain": a cheap model scrapes raw info; the frontier model digests it into stimulus.

## C. Convergence Data Model & State Machine (for the PRD)

```
[Comment Thread] ──signal──┐  (lazy-approve / dispute)
                           ▼
              [Change Proposal] ◀── Votable Object #1 (adopt?)
                    │ on conflict
                    ▼
        [Variant A / B / C] ◀── Votable Object #2 (pairwise compare)
                    │
        agreed → apply  |  unresolved → carry-over (next round)
                    ▼
     [Section Ratify] → [Document Milestone]   (milestone gates)
       [Constitution]  ◀── meta-level, same engine
       weighted by finite vote budget + quant/qual dual track

Comment state: [unreviewed]→[clarifying]→[agreed]→applied
                                        └→[disputed]→carry-over
                                        └→[silent]→lazy-approve→applied
```

**Weighted consensus** = Σ(approval × weight) / Σ(weight), where weight = f(evidence quality, vote intensity, relevance/expertise). High naive + low weighted = fragile/pseudo-consensus → risk flag.

## D. Rejected / Reframed Alternatives (rationale preserved)

- **AI Delegate (per-member proxy that decides on your behalf)** — REJECTED. Representation is structurally impossible (humans don't fully know their own preferences; blame for proxy decisions is inevitable; learning a person well enough is unsolved). Reframed to *augmentation*: AI assembles evidence and drafts; humans decide.
- **Hyper-reactive living document (edits on every comment)** — REJECTED. Causes document churn nobody can track. Reframed to collect→clarify→batch.
- **CODEOWNERS-style mandatory section approvers** — DEFERRED/CAUTIONED. Risks becoming a team-politics/power-game vector. Prefer weak relevance hints or evidence-weighting instead of hard gates.
- **Hand-written constitution set by an authority** — REJECTED. Rule-setter dominates system behavior (dangerous with authoritarian/low-competence rule-setters). Reframed to self-governing meta-convergence.
- **Forcing all signal to be quantitative** — REJECTED. Some signal is irreducibly qualitative; quant/qual dual track keeps narrative as a first-class citizen.
- **GitHub-PR-style unanimity gate** — REJECTED for convergence. Blocks on unresponsive members → paralysis. Reframed to partial convergence + carry-over + lazy consensus.

## E. Competitive Landscape — Sources (from discovery research)

- Google Docs + Gemini — comment summarize/respond, suggested edits private until approved. support.google.com/docs/answer/14206696 ; blog.google (Mar 2026 Workspace updates)
- Notion AI 3.0 — multi-step Agents, workspace Q&A, Suggestions (tracked-change) mode. skywork.ai notion-ai-review-2025
- Confluence + Atlassian Intelligence / Rovo — summarize comments → recap + action items; Rovo in all paid tiers. eesel.ai ; atlassian.com
- Microsoft Loop + Copilot / Copilot Pages — AI-generated editable canvases, "Copilot Loop." microsoft.com/microsoft-loop
- Coda AI — decision/summary extraction. eesel.ai/blog/coda-ai
- Google Antigravity (Nov 2025, agent-first), Cursor, Windsurf — parallel multi-agent orchestration, code-only. codecademy.com agentic-ide-comparison
- Pol.is (PCA + k-means opinion clustering), Remesh (real-time, vote-inference) — consensus on opinions, not artifacts. arxiv.org/html/2306.11932 ; knightcolumbia.org
- ADR tooling — MADR, adr-log, Archyl — static decision logs. adr.github.io/adr-tooling
- Research framing — multi-agent debate/consensus (ICLR 2025), AI-mediated deliberation (Knight/Columbia, Habermas machine), decision provenance (Singh et al., arxiv 1804.05741), Agent-as-a-Judge/ChatEval.
- Market timing — Faros/LinearB: AI teams merge ~98% more PRs, review time +91% ("from generating to deciding"). faros.ai/blog/ai-software-engineering ; codacy.com. Decision-intelligence market ~$17.4B→$20.7B (2025→2026). gitnux.org

## F. Design Philosophy (carry into all downstream docs)

1. **Trust is the scarce resource.** Every feature is justified by whether it preserves or erodes the team's trust in the system. When uncertain, the system stays silent — a bad suggestion is worse than none.
2. **Power must be neutralized by structure, not policy.** Evidence-weighting (applied to humans regardless of rank), transparency-as-defense, self-governing constitution, and coercion-free accountability (ignored-warning record) replace social/political enforcement.
