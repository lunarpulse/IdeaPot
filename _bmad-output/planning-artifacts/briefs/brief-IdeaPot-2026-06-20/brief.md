---
title: "Product Brief: IdeaPot"
status: final
created: 2026-06-20
updated: 2026-06-20
source: ../../../brainstorming/brainstorming-session-2026-06-20-001.md
purpose: personal build blueprint
form_factor: hybrid (web collaboration UI + local CLI/daemon)
build_model: open-source core + commercial hosting
---

# Product Brief: IdeaPot

## Executive Summary

IdeaPot is a **team convergence engine for AI-generated artifacts**. As AI drafts PRDs, ADRs, design docs, and RFCs faster and cheaper than ever, the bottleneck has moved from *generating* an artifact to *converging a team on it* — turning many people's comments into an agreed-upon, accountable, version-controlled result. Today that convergence is manual and lossy: run an AI/BMAD workflow locally, paste the output into Confluence, hold a Teams meeting, hand-collect anchored comments, re-feed them to an AI, and repeat until everyone is (tacitly) happy — with no record of which comment caused which change, or why.

IdeaPot closes that loop. Comments attach to an AI-drafted document; the document itself behaves as an agent that **clarifies intent, batches input, and proposes evidence-backed changes**; the team **votes on concrete change-proposals and variant comparisons**; agreed changes merge while disputed ones carry over; and every step is recorded in an **immutable provenance DAG** — `git blame` for decisions. The design philosophy throughout: *trust is the scarce resource* ("a bad suggestion is worse than none") and *organizational power must be neutralized by structure, not policy* (evidence-weighted consensus that applies the same standard to a junior engineer and a senior architect).

The wedge is **BMAD-method workflow outputs** — a sound entry point because no incumbent owns AI-artifact convergence — but BMAD is the first adapter, not the ceiling. The ceiling is *any* AI-drafted artifact a team must converge on. This is a personal build blueprint for an open-source core with a commercial hosted tier, delivered as a hybrid product: a web multiplayer convergence UI backed by a local CLI/daemon for context acquisition and model routing.

## The Problem

A single director using BMAD-method (or any AI workflow tool) gets excellent first-draft artifacts. The moment a *team* needs to agree on one, the process collapses into manual coordination:

1. Run the workflow locally with an AI coding tool → produce artifacts.
2. Post the output to Confluence.
3. Schedule a Microsoft Teams meeting to discuss.
4. Team members comment on the Confluence page during/after the meeting.
5. **Manually** collect the anchored comments.
6. Re-feed them to an AI agent to ratify/modify the output.
7. Re-post → repeat until consensus.

The costs are concrete and recurring:

- **No comment→change traceability.** Why a section changed — and which objection drove it — is lost between iterations.
- **Fully manual convergence.** Copy/paste, meeting coordination, and comment aggregation are all human labor.
- **Tool fragmentation.** BMAD (local), Confluence (wiki), Teams (meeting), and the AI agent (regeneration) are four disconnected systems.
- **No provenance.** Who decided what, when, and on what evidence is unrecorded — so six months later no one can reconstruct *why*.
- **No structured consensus.** Agreement is implicit and tacit, never measured; the loudest or highest-ranked voice wins by default.

This is not a niche annoyance. The broader industry signal in 2025–2026 is a measurable shift "from generating to deciding": teams using AI merge dramatically more changes but spend far longer reviewing them — the bottleneck moved from writing to deciding whether the output is good. IdeaPot targets exactly that bottleneck for planning artifacts.

## The Solution

A closed, instrumented convergence loop with the artifact at its center:

```
comment → async clarification (intent + blast radius)
        → batch collection (only clarified comments enter)
        → evidence-backed Change Proposal  (vote)
            └ on conflict → Variant A/B/C   (pairwise vote)
        → agreed: apply  |  disputed: carry-over to next round
        → every step recorded in an immutable provenance DAG
```

Core mechanisms (each justified by a trust- or power-failure mode the design must resist):

- **React without over-reacting.** The document does not edit on every keystroke of feedback. It first clarifies a comment's *true intent and blast radius*, batches clarified comments, then proposes changes — preventing the document-churn that makes a living doc unreadable.
- **Vote on the change, not the opinion.** The two first-class votable objects are **Change Proposals** (adopt this concrete edit?) and **Variant Comparisons** (pairwise pick among conflict-derived alternatives). Comment threads are *signal*, not ballots.
- **Evidence-weighted consensus.** "90% consensus" means reliability-corrected agreement — weighted by evidence quality, vote intensity (a finite per-session vote budget), and the voter's actual relevance to the section — not a headcount. This catches *pseudo-consensus* ("everyone clicked approve, but the domain expert dissented") and structurally defends against gaslighting by verbose high-rankers. The same evidence standard applies to humans and AI alike.
- **Partial convergence with carry-over and lazy consensus.** Unlike a PR that blocks until unanimous, agreed items advance immediately; disputes are isolated and carried forward; silence defaults to approval. This prevents decision paralysis without forcing premature agreement.
- **Diverge ↔ converge as a controlled variable.** The system actively balances groupthink (too-fast) against paralysis (too-slow), issuing bounded divergence prompts to refine human thinking and reopening localized re-divergence when new information arrives.
- **Provenance as the spine.** An immutable DAG records every comment, clarification, proposal, vote, approval, merge — and every *ignored warning* ("the system flagged this; the author proceeded anyway"). The AI never judges; the record speaks. This enables decision archaeology and, over time, decision-quality analytics.
- **Self-governing constitution.** Team guardrails ("security > speed") are not handed down by whoever holds the pen — they are converged through the *same engine*, versioned and provenance-tracked, so even the rules are accountable.

Under the hood, a multi-agent architecture executes the loop (summarized here; full detail in the architecture document and addendum): a **Context Curator** (the trust-ceiling-setting agent that engineers the right per-teammate, shared, and relevance-based context), a **Synthesizer** (intent-faithful change generation with conflict detection/mediation), separate **Devil's Advocate** (stimulates human divergence) and **Refuter** (adversarially gates AI suggestions before humans see them, using *heterogeneous* frontier models so biases cancel), an autonomous **Session Master** (flow control with a time-based circuit-breaker against its own deadlock), a **Consensus Detector**, a **Constitution Guardian**, and an always-on **Provenance Tracker**. Cheap models do information *acquisition* (bash/URL/repo); frontier models do *digestion* — the split follows task type, not phase.

## What Makes This Different

The market has every ingredient, but no one has assembled them at the seam IdeaPot targets:

- **Collaborative doc + AI suites** (Google Docs + Gemini, Notion AI Agents, Confluence + Rovo, Microsoft Loop + Copilot, Coda AI) *summarize* comments and offer tracked-change suggestions — but none close a **comment→AI-regeneration loop with decision provenance**.
- **Agentic IDEs** (Google Antigravity, Cursor, Windsurf) do multi-agent orchestration — but **code-only**, with no group-consensus layer.
- **Deliberation tools** (Pol.is, Remesh) converge large groups — but on **opinions, not an iterating artifact**, and they cluster *votes*, never weighting by evidence quality.
- **Decision-log / ADR tooling** records decisions — but **statically**, with no AI regeneration, no voting, and no longitudinal analytics.

IdeaPot's defensible whitespace is the **assembly**: closed comment→regeneration loop **+** structured variant voting **+** evidence-weighted (anti-gaslighting) consensus **+** immutable decision-lineage DAG **+** adversarial multi-agent pre-review — landing precisely on the validated "generation outpaces convergence" bottleneck.

**Honest moat assessment.** Execution speed alone is not a moat here: incumbents (Notion Agents, Antigravity, Atlassian Rovo) are advancing on adjacent primitives and could add comment-regeneration. The **hardest-to-copy, lead-with moats are provenance/decision-lineage and evidence-weighted consensus** — they require a coherent data model and a governance philosophy, not just another model call, and they compound in value over time (the longer a team uses IdeaPot, the more its decision history is worth). The BMAD-community wedge plus an open-source core is a distribution moat, not a technical one — credible but not sufficient on its own.

## Who This Serves

- **Primary (wedge): software-engineering teams using BMAD-method.** A tech lead/director who already produces AI-drafted planning artifacts and is drowning in the manual Confluence→Teams→re-feed loop. Success for them: the team converges on a PRD/architecture doc in fewer, shorter cycles, with a permanent record of *why* each decision was made.
- **Secondary (expansion): cross-functional teams** — PM, design, QA, stakeholders — converging on any AI-drafted artifact (RFC, ADR, design doc, policy). [ASSUMPTION] Adoption flows outward from the engineering team that first installs it, as adjacent functions are pulled into the same documents.
- **Anti-persona:** teams seeking an *AI delegate* that decides on a member's behalf. IdeaPot deliberately does **not** do representation (it is structurally impossible and erodes trust); it augments human decision-making, never replaces it.

## How It Works (Form Factor)

A **hybrid** product:

- **Web multiplayer convergence UI** — the Google-Docs-like surface where teams comment, see change-proposals and variants, vote, and watch consensus state. This is where humans live.
- **Local CLI/daemon** — handles context acquisition (bash, URL, git repository per source-inherited access boundaries), model routing (cheap-acquisition / frontier-digestion, heterogeneous-model panels), and local BMAD workflow execution. This is where trust-critical, privacy-sensitive, and cost-sensitive work happens.

[ASSUMPTION] The web UI and local daemon communicate over an authenticated local/remote bridge; self-hosted deployments run both within the team's trust boundary so that source-inherited ACLs (git/wiki) and sensitive context never leave it. To be specified in the architecture document.

## Success Criteria

Right-sized for a personal build blueprint — signals that prove the core thesis before scale:

- **Trust retention (the existential metric).** Teams keep AI suggestions *enabled* rather than muting them and reverting to manual. [ASSUMPTION] Target: suggestion-accept or constructive-engage rate high enough that the team never disables the loop.
- **Convergence-loop adoption.** A real team takes at least one artifact from AI draft → team-converged → ratified entirely inside IdeaPot, with zero Confluence/Teams round-trips.
- **Time-to-consensus reduction.** Measurable drop in iteration cycles vs. the manual baseline. [ASSUMPTION] Target to be set against a measured baseline of the current manual loop.
- **Provenance completeness.** Any ratified decision can be traced — via the DAG — back to the originating comments, objections, evidence, and votes (decision archaeology actually works).
- **Anti-capture in practice.** At least one instance where evidence-weighting visibly changes an outcome a pure headcount or rank-based process would have decided differently.

## Scope

**In (MVP wedge):** the minimal end-to-end convergence loop — comment → async clarification → batch → Change Proposal → vote → apply/carry-over → provenance record — for a single BMAD-drafted artifact, with the two votable objects (Change Proposal and Variant Comparison), weighted consensus, lazy consensus, and the immutable provenance DAG. Source-grounded suggestions (no hallucinated proposals). The Synthesizer, Context Curator, and Provenance Tracker as the first agents.

**Out (deliberately deferred):**
- The full 10-agent panel (Devil's Advocate, Refuter pre-review, Constitution Guardian, autonomous Session Master) — phased in after the core loop proves trustworthy.
- Decision-quality analytics over time (#9) — requires accumulated provenance data first.
- Non-BMAD adapters (RFC/ADR/policy) — the universal-engine ambition is real, but BMAD ships first.
- Onboarding tutor, advanced governance configurability, cross-functional-specific UX.

**Boundary principle:** ship the loop that earns trust; everything else stacks on a trusted core.

## Build & Deployment Model

**Open-source core + commercial hosting.** The convergence engine and BMAD adapter are open source (reinforcing the BMAD-community distribution wedge and the trust/transparency philosophy — fitting for a product whose thesis is auditability). Revenue comes from a **managed hosted tier** and **self-hosted enterprise** (the latter is the natural home for source-inherited ACLs and privacy-sensitive teams). [ASSUMPTION] Pricing/packaging deferred — not needed for a build blueprint; flagged for a later business pass.

## Vision

In 2–3 years, IdeaPot is the **decision-convergence layer for the AI-generation era** — the place teams go when AI has produced a draft and humans must accountably agree on it. BMAD is one of many adapters; the engine is artifact-agnostic. The accumulated provenance becomes an organization's **decision memory**: not just *what* was decided, but *why*, *on what evidence*, and *who was reliably right over time* — an asset that compounds and that competitors built on comment-summarization cannot retroactively reconstruct.

## Risks & Open Questions

- **Trust threshold is unforgiving.** If early suggestions are off-target, teams mute the system and never come back. The Context Curator (suggestion quality = context quality) is therefore not optional — it gates the entire product's viability.
- **Incumbent convergence.** Notion Agents / Antigravity / Rovo are moving on adjacent primitives. Mitigation: lead with the hardest-to-copy moats (provenance + evidence-weighting), not with features they can fast-follow.
- **Cost of multi-agent + frontier digestion.** Heterogeneous-model panels and adversarial pre-review improve quality but cost tokens and latency. The acquisition/digestion split and bounded budgets are the cost-control levers; real economics need validation. [OPEN]
- **Hybrid complexity.** Web UI + local daemon + model routing + source-inherited ACLs is the most ambitious form factor chosen; architecture must keep the daemon's responsibilities crisp. [OPEN]
- **Governance legitimacy.** The self-governing constitution defuses rule-setter domination *in theory*; whether teams actually adopt meta-convergence over rules needs real-world testing. [OPEN]
