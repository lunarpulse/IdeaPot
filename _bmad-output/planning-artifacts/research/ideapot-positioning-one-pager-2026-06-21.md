---
title: "IdeaPot Positioning — One Pager"
status: final
created: 2026-06-21
updated: 2026-06-21
source: ../research/domain-ideapot-competitive-differentiation-in-ai-native-document-convergence-tools-research-2026-06-21.md
audience: internal alignment — every external message derives from this
---

# IdeaPot — Positioning (One Pager)

## The positioning statement

> **For teams that use AI to draft planning artifacts (PRDs, RFCs, ADRs, architecture docs) and then struggle to converge on them, IdeaPot is the decision-convergence layer for the AI-generation era — the place a team goes when AI has produced a draft and humans must accountably agree on it.**
>
> Unlike Google Antigravity (which builds code), Claude Design (which co-creates), or Google Docs (which summarizes comments), IdeaPot closes the loop: comments become evidence-backed change proposals, the team votes on concrete changes and pairwise variants, consensus is weighted by evidence — not rank — and every step is recorded in an immutable provenance DAG that becomes the organization's decision memory. The longer a team uses it, the more that memory is worth, because no competitor can retroactively reconstruct *why*.

## The one diagram

```mermaid
flowchart LR
    Draft["AI drafts the artifact<br/>(Antigravity · Claude · BMAD)"]
    Gap["{ convergence gap }<br/>manual · lossy · unrecorded"]
    Converge["IdeaPot converges the team<br/>clarify → propose → vote → ratify"]
    Memory["Decision memory<br/>immutable provenance DAG"]

    Draft --> Gap --> Converge --> Memory
    Memory -. "compounds daily;<br/>cannot be retroactively rebuilt" .-> Converge

    style Gap fill:#ffe0e0,stroke:#c33
    style Converge fill:#e0ffe0,stroke:#393
    style Memory fill:#e0f0ff,stroke:#369
```

**The red box is the market. The green box is IdeaPot.** Generation tools feed in; nothing today handles the convergence. IdeaPot does, and the blue box — decision memory — is the asset that compounds.

## Who it's for

- **Primary (wedge):** software-engineering teams using BMAD-method — a tech lead/director drowning in the manual Confluence→Teams→re-feed loop.
- **Secondary (expansion):** cross-functional teams (PM, design, QA, stakeholders) converging on any AI-drafted artifact.
- **Anti-persona:** teams wanting an *AI delegate* that decides on a member's behalf. IdeaPot augments human decisions; it never replaces them.

## The four moats (ranked, hardest-to-copy first)

```mermaid
graph TB
    subgraph T1["🥇 TIER 1 — structural (cannot fast-follow)"]
        M1["1 · Decision provenance DAG<br/>= product feature + compounding asset<br/>+ EU AI Act compliance asset"]
        M2["2 · Evidence-weighted consensus<br/>= a governance philosophy,<br/>not a model call"]
    end
    subgraph T2["🥈 TIER 2 — assembly (the combination is the moat)"]
        M3["3 · Closed comment→regeneration loop<br/>+ variant voting"]
        M4["4 · Heterogeneous-model adversarial pre-review<br/>(Refuter, v2)"]
    end
    subgraph T3["🥉 TIER 3 — distribution (pair, never lead alone)"]
        M5["5 · BMAD wedge + open-source core"]
    end
    T1 --> T2 --> T3
    style T1 fill:#e8f5e9,stroke:#2e7d32
    style T2 fill:#fff8e1,stroke:#f9a825
    style T3 fill:#fce4ec,stroke:#c2185b
```

**Lead with Tier 1. Always.** Tier 3 alone loses to incumbents who can copy the surface.

## What we do NOT compete on (anti-positioning)

- ❌ Agentic code generation → Antigravity, Cursor, Windsurf own this
- ❌ AI co-authoring of visuals/docs → Claude Design, Google Docs own this
- ❌ Comment summarization → free feature in every doc suite
- ❌ Multi-agent orchestration *per se* → commoditized by Antigravity 2.0 and Copilot Studio
- ❌ Generic real-time co-editing → table stakes since the 2010s

## Why now (the two tailwinds)

1. **The bottleneck is now measured.** Faros AI's 2025 "AI Productivity Paradox" report (10,000+ developers, 1,255 teams): high-AI teams merge **+98% PRs** but review time rises **~90%**. Developers spend **11.4 hrs/week reviewing vs. 9.8 writing**. **96% don't trust AI accuracy.** Generation outpaces convergence — empirically, not rhetorically.
2. **EU AI Act audit-trail enforcement (2026, Q3 supervisory reviews).** Immutable, tamper-evident decision logs are now a *regulatory requirement*. IdeaPot's provenance spine is audit-ready by design — a compliance asset cloud-only incumbents lack.

## The proof demo (what competitors cannot copy)

> *Trace one ratified section of a PRD back through the DAG — to the three comments, the two objections, the benchmark link a junior engineer attached, and the vote where evidence overruled a senior architect. Six months later, the record still says exactly why.*

That demo is the moat in action. No amount of comment-summarization reproduces it.

## The compounding lock-in

Decision memory grows more valuable every day a team uses IdeaPot — and **cannot be retroactively reconstructed** by a competitor. This is positive lock-in for the user (their institutional memory) and negative lock-in for competitors (they can't catch up by feature-copying).

## Sources

Full evidence + 35 cited URLs: `research/domain-ideapot-competitive-differentiation-in-ai-native-document-convergence-tools-research-2026-06-21.md`.
