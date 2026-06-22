---
title: "IdeaPot Competitor Battlecard"
status: final
created: 2026-06-21
updated: 2026-06-21
source: ../research/domain-ideapot-competitive-differentiation-in-ai-native-document-convergence-tools-research-2026-06-21.md
audience: internal — sales, pitch, founder conversations
---

# IdeaPot Competitor Battlecard

> **One-line:** *Antigravity builds code. Claude co-creates. Docs summarizes. **IdeaPot converges a team accountably.***

## The landscape at a glance

```mermaid
graph TD
    subgraph GEN["Generation (commoditized — do NOT lead here)"]
        A["Agentic code IDEs<br/>Antigravity · Cursor · Windsurf"]
        B["AI co-authoring<br/>Claude Design · Google Docs+Gemini"]
        C["Comment summarization<br/>Notion AI · Confluence+Rovo · Loop+Copilot"]
    end
    subgraph CONV["Convergence (unclaimed whitespace — IdeaPot's seam)"]
        D["Comment → AI regeneration loop"]
        E["Structured change-proposal + variant voting"]
        F["Evidence-weighted anti-gaslighting consensus"]
        G["Immutable decision-provenance DAG"]
    end
    GEN -. "adjacent, not overlapping" .-> CONV
    style GEN fill:#fff3f3,stroke:#c33
    style CONV fill:#f3fff3,stroke:#393
```

**Read this diagram first.** Every named competitor lives in the red box — *generation*. IdeaPot lives in the green box — *convergence*. They are adjacent, not overlapping. That adjacency is the entire strategy.

## Competitor cards

### 🟦 Google Antigravity IDE 2.0

| | |
|---|---|
| **What it is** | Agent-first development platform. Launched **May 19, 2026 at I/O** as a standalone desktop app + CLI + SDK. $100/mo AI Ultra plan. Gemini 3 Pro / 3.5 Flash. |
| **What it does** | Multi-agent orchestration — parallel agents plan/execute/verify **code** across editor, terminal, browser. Human reviews the plan before code changes. |
| **What it CANNOT do** | **Code-only.** No group-consensus layer. No comment→regeneration loop on artifacts. No decision provenance. Governance is an acknowledged open question in their own materials. |
| **When they come up** | "Why not just use Antigravity for our planning docs?" |
| **Our answer** | *"Antigravity is brilliant at code. It has nothing to say when five humans must agree on a PRD. IdeaPot is the layer above any agentic tool — including Antigravity — where the team converges on what to build in the first place."* |

### 🟪 Anthropic Claude (Design + Artifacts + Projects)

| | |
|---|---|
| **What it is** | **Claude Design** (Anthropic Labs, ~April 2026): co-create visuals — designs, prototypes, slides, one-pagers. Org-scoped sharing (private / link-view / org-edit). Exports to Canva/PDF/PPTX/HTML. Artifacts + Projects for long-form co-authoring with Claude. Opus 4.6 (May 2026). |
| **What it does** | Real-time co-authoring + chat-with-Claude on documents and visuals; org-level sharing and iteration. |
| **What it CANNOT do** | **No structured voting. No change proposals. No evidence-weighting. No decision provenance.** Collaboration is co-editing + comment, not convergence. |
| **When they come up** | "Claude Design already lets my team collaborate on docs with AI." |
| **Our answer** | *"Co-authoring is not the same as deciding. Claude Design helps you write together; it has no concept of 'the team has agreed on this change, here's why, here's who objected.' When the doc must be ratified, not just edited, that's IdeaPot."* |

### 🟩 Google Docs + Gemini (2026)

| | |
|---|---|
| **What it is** | Gemini expanded across Docs/Sheets/Slides/Drive in 2026. "Ask Gemini in Drive." Tone/style conflict detection. Review & accept AI edits. |
| **What it does** | AI drafting, tonal consistency, summarization, AI-edits review. |
| **What it CANNOT do** | **Summarizes comments and offers tracked-change suggestions — does not close a comment→AI-regeneration loop with voting or provenance.** Agreement stays implicit. |
| **When they come up** | "We already use Google Docs." |
| **Our answer** | *"Docs is where you write. IdeaPot is where you decide. Docs will tell you a comment exists; it won't tell you, six months later, which objection changed section 4 and on what evidence. That memory is the product."* |

## Adjacent incumbents (one-liners)

| Player | Capability | Why it's not convergence |
|---|---|---|
| **Notion AI Agents** | Page summaries, updates, tasks from prompts | No regeneration loop, no voting, no provenance |
| **Confluence + Rovo** | Summarize pages, extract decisions/risks | Static decision *extraction* — not a convergence engine |
| **MS Loop + Copilot** | Agents across M365, strong governance | Agent orchestration — no structured consensus on an iterating artifact |
| **Pol.is / Remesh** | Cluster participant votes into perspectives | **Opinions, not artifacts.** Cluster votes, never weight by evidence |
| **Decision-log / ADR tools** | Record decisions statically | No AI regeneration, no voting, no longitudinal analytics |

## The capability matrix (the closing slide)

| Capability | Antigravity | Claude Design | Docs+Gemini | Notion/Rovo/Loop | Pol.is/Remesh | **IdeaPot** |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| AI generation / drafting | ✅ code | ✅ docs/visuals | ✅ docs | ✅ docs | ❌ | ✅ (via Comments) |
| Comment summarization | — | partial | ✅ | ✅ | — | ✅ |
| Multi-agent orchestration | ✅ | — | — | ✅ | — | ✅ (v2 panel) |
| **Comment→regeneration loop** | ❌ | ❌ | ❌ | ❌ | ❌ | **✅** |
| **Change proposals + variant voting** | ❌ | ❌ | ❌ | ❌ | partial | **✅** |
| **Evidence-weighted consensus** | ❌ | ❌ | ❌ | ❌ | ❌ | **✅** |
| **Immutable decision provenance DAG** | ❌ | ❌ | ❌ | ❌ | ❌ | **✅** |
| **Adversarial pre-review (heterogeneous models)** | ❌ | ❌ | ❌ | ❌ | ❌ | **✅ (v2)** |

**The four ✅ in IdeaPot's column are the whitespace. No competitor has them.**

## Objection handling (quick)

| Objection | Response |
|---|---|
| "They'll just add this." | *"They can add comment-summarization overnight. They cannot retrofit a provenance data model that's been recording your decisions for a year — that history is the moat, and it compounds."* |
| "AI can decide for us." | *"IdeaPot deliberately does not do representation. An AI delegate erodes trust. We augment human decisions; the record speaks."* |
| "Just use a meeting." | *"A meeting produces a tacit, unrecorded agreement. Six months later no one remembers why. IdeaPot produces a ratified decision with a full causal chain — `git blame` for decisions."* |
| "Pol.is does consensus." | *"Pol.is converges crowds on opinions. IdeaPot converges a bounded team on one iterating artifact, weighted by evidence — not headcount."* |

## Sources

Full evidence and URLs: `research/domain-ideapot-competitive-differentiation-in-ai-native-document-convergence-tools-research-2026-06-21.md`. Key citations: Antigravity 2.0 (I/O 2026, actgsys.com); Claude Design (anthropic.com/news/claude-design-anthropic-labs); Gemini in Docs (workspace.google.com/products/docs/ai/); Faros AI Productivity Paradox (byteiota.com); EU AI Act audit trails (bespokementis.com, kakunin.ai).
