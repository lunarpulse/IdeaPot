---
title: Source Reconciliation — IdeaPot PRD
status: review
created: 2026-06-20
prd: ./prd.md
sources:
  - ../../briefs/brief-IdeaPot-2026-06-20/brief.md
  - ../../briefs/brief-IdeaPot-2026-06-20/addendum.md
  - ../../../brainstorming/brainstorming-session-2026-06-20-001.md
---

# Source Reconciliation — IdeaPot PRD

Purpose: surface content present in the source documents (Product Brief, Brief Addendum, Brainstorming session) but **missing or weakened** in the PRD. Each finding is tagged:

- **[DROP-SHOULD-ADD]** — genuinely dropped content that belongs in the MVP PRD (or its body).
- **[DEFER-OK]** — correctly deferred to v2+; documented here only to confirm it was a deliberate cut, not an accident.
- **[ADDENDUM]** — belongs in a PRD addendum / the architecture doc rather than the PRD body (or already lives there).

A scope guardrail was applied per the reconciliation brief: the full 10-agent panel (Devil's Advocate, Refuter, Constitution Guardian, autonomous Session Master), decision-quality analytics, non-BMAD adapters, heterogeneous-model MoE, onboarding tutor, and rich individual-context modeling are **intentionally OUT of MVP** and are NOT flagged as gaps.

---

## Headline assessment

The PRD is a faithful, high-fidelity distillation of the sources. The MVP loop (comment → clarify → batch → propose → vote → apply/carry-over → provenance) is fully captured, and the rejected alternatives are mostly converted into explicit Non-Goals. The **design philosophy is well-reflected**:

- *Trust is the scarce resource* → strongly encoded: silence-over-hallucination (FR-8, FR-12, Safety guardrail), trust > availability (NFR-5), SM-1 trust-retention as the existential metric, counter-metrics SM-C1/SM-C2 (don't game volume/apply-rate), Context Curator framed as the viability gate (§4.8).
- *Power neutralized by structure, not policy* → encoded via Weighted Consensus (FR-16), coercion-free Ignored-Warning record (FR-22, "record, not gate"), all-Members-see-all-threads transparency (FR-2 / §4.1), and Non-Goals that bar rank gates and section-owner politics (§5).

The gaps below are therefore mostly **small but real** philosophy/data-model items, plus confirmation of deliberate deferrals. Two are worth adding to the PRD body; the rest are strengthen-or-confirm.

---

## Findings by source

### 1. Product Brief (`brief.md`)

Most brief content maps cleanly into the PRD (vision, problem, solution mechanisms, non-users/anti-persona, platform, OSS-core + hosted + self-hosted build model, "Why Now"). Material deltas:

- **[DROP-SHOULD-ADD] — "The same evidence standard applies to humans *and AI* alike."**
  Brief §Solution states the evidence/grounding standard is symmetric across human claims and AI suggestions. The PRD enforces grounding on AI proposals (FR-8) and evidence-weighting on human votes (FR-16) *separately*, but never states the symmetry as a principle. Small but philosophy-load-bearing (it's the crux of the anti-gaslighting argument: a verbose high-ranker's unfounded assertion is attenuated by the *same* rule that bars a hallucinated proposal). Recommend a one-line addition to the Vision or Guardrails making the symmetry explicit.

- **[DEFER-OK] — Self-governing constitution as a *lead* moat.**
  Brief positions the self-governing constitution (Theme 3) as a top-tier, hard-to-copy moat. PRD correctly defers Constitution & Guardian to v2 (§6.2, "term defined now, enforcement later"). Confirmed deliberate.

- **[DEFER-OK] — "Decision memory / who was reliably right over time" and the honest moat assessment.**
  Brief §Vision + §What-Makes-Different. These are decision-quality analytics (explicitly v2+) and strategic/business framing that belongs in the brief, not the PRD body. Not a gap.

- **[DEFER-OK] — Active diverge↔converge balancing ("convergence speed as a control variable," bounded divergence prompts).**
  Brief §Solution. The *paralysis* side is handled in MVP (partial convergence FR-17, lazy consensus FR-18, localized reopen FR-19). The *groupthink* side (active divergence stimulation) rides with Devil's Advocate / Session Master — correctly v2.

### 2. Brief Addendum (`addendum.md`)

- **[DROP-SHOULD-ADD] — Quant/Qual dual track (Addendum §C "weighted by … quant/qual dual track"; §D rejected alternative "Forcing all signal to be quantitative — REJECTED").**
  This is a *recorded rejected alternative with rationale* and a design principle: some signal is irreducibly qualitative; narrative must remain a first-class citizen and must not be coerced into numeric scores. The PRD's consensus model is heavily quantitative (Weighted Consensus formula, Vote Budget) and defines Comment Thread as "Signal, not a ballot" — which gestures at the idea — but there is **no Non-Goal or guardrail** preventing the "everything must be a number" failure mode. Given SM-C1/SM-C2 already guard against gaming numbers, a matching Non-Goal ("No forcing qualitative signal into scores; narrative/Comment-Thread context is first-class") closes the loop cleanly. Recommend adding to §5 Non-Goals or Constraints/Guardrails.

- **[DROP-SHOULD-ADD] — Section-ratify → Document-milestone gates + explicit Comment state machine (Addendum §C, headed "for the PRD").**
  Addendum §C is explicitly tagged *for the PRD* and includes `[Section Ratify] → [Document Milestone] (milestone gates)` and the comment state machine `[unreviewed]→[clarifying]→[agreed]→applied | [disputed]→carry-over | [silent]→lazy-approve`. The PRD operationalizes per-section consensus (FR-16) and the apply/carry-over/lazy transitions (FR-17/18), and reopen is section-scoped (FR-19) — but:
    - "**Ratified / Ratification**" is used throughout (Vision, UJ-1 climax, SM-2, SM-4) yet is **not in the Glossary** and has **no FR** that declares a section ratified or the document reaching a milestone. The §4.6 state machine stops at apply/carry-over; the document-level "ratified" terminal state is implied, never specified.
    - The `[unreviewed]` initial state is not named.
  Recommend: add **Ratification / Document Milestone** to the Glossary and a short FR (or consequence under FR-17) for declaring section ratification / document-milestone state, so SM-2/SM-4 ("import → ratified," "every ratified change traceable") have a defined target.

- **[ADDENDUM] — Sync-converge / Async-diverge isomorphism (Addendum §B).**
  §B is already explicitly "for the Architecture document." The PRD captures the *async* clarification/divergence side (§4.2, lazy-consensus window) but leans toward **fully-async convergence** (UJ-1 climax: "Daniel never scheduled a meeting"), which sits in mild tension with the source's "convergence is *synchronous by default* — preserves meeting value while removing waste." This is an architecture/UX detail, not a PRD-body requirement, and it already lives in the addendum. Flag for the architect to reconcile (does MVP support a synchronous convergence session, or is it async-only?), but no PRD change required.

- **[ADDENDUM] — "Self-governing constitution must NOT be hand-written" (Addendum §D rejected alt).**
  The *design constraint* for when Constitution lands (v2): rules are meta-converged, never authored by a single rule-setter. PRD defers the feature correctly; the constraint should be carried forward in the addendum/architecture as a forward-design note so v2 doesn't regress to hand-written rules.

- **[DEFER-OK] — Full 10-agent roster, three-layer model routing detail, separation principles (measurer≠decider, stimulator≠verifier, enactment≠interpretation).**
  Addendum §A. The deciding/critic agents are v2; the only separation principle that matters in MVP — Provenance Tracker "never silent" — is captured (Glossary, §4.7). Confirmed.

- **[ADDENDUM] — Design Philosophy §F.**
  Both pillars are reflected (see Headline). One sub-pillar, **transparency-as-defense**, is present only as an FR-2 consequence and §4.1 prose, not as a *named* cross-cutting guardrail. See finding 3 below; optional to elevate.

### 3. Brainstorming session (`brainstorming-session-2026-06-20-001.md`)

The 38 ideas trace cleanly into the brief/addendum/PRD. Deltas not already covered above:

- **[DROP-SHOULD-ADD] — #26 Quant + Qual Dual Track.** Same finding as Addendum §D (consolidated above). Origin idea.

- **[ADDENDUM/strengthen] — #14 Transparency-as-Defense.**
  A pillar of "power neutralized by structure" (defense via social accountability, not cryptography; log everything for audit). Present in the PRD as FR-2's consequence ("All Members can see all Comment Threads") and §4.1's "transparency-as-defense" aside, but **not elevated** to the Constraints/Guardrails or NFR section where the other structural-power mechanisms are named. Optional: add a one-line Privacy/Safety guardrail naming transparency-as-defense, so the philosophy pillar is first-class rather than buried in a feature description. Low effort, improves traceability.

- **[DEFER-OK] — #8 configurable DAG granularity ("dynamic graduality," per-team).**
  PRD ships full-granularity provenance (FR-20) as the default; per-team granularity config falls under "advanced governance configurability — later" (§6.2). Confirmed deliberate.

- **[DEFER-OK] — #9 decision-quality analytics; #10 bounded divergence bursts; #12 active groupthink–paralysis balancer; #17 onboarding tutor; #22 heterogeneous-model MoE; #23 Refuter gate; #24 Session Master; #25/#38 Constitution + Guardian; #32 Devil's Advocate; #33 Refuter; #35 circuit-breaker.**
  All explicitly deferred in §6.2. Confirmed — not flagged.

- **[DEFER-OK] — #6 three-layer context (Individual layer).**
  PRD ships a *minimal* Context Curator (Shared + Relevance + access boundary, FR-23/24); Individual per-member expertise/history modeling is deferred (§4.8 "richer individual-context modeling is deferred," §6.2). Confirmed.

---

## Recommended PRD edits (prioritized)

1. **[DROP-SHOULD-ADD] Add Quant/Qual dual-track guardrail.** New Non-Goal (§5) or Constraints/Guardrails line: qualitative/narrative signal (Comment Threads) is first-class and is never forced into numeric scores. Pairs naturally with SM-C1/SM-C2. (Origin: Addendum §D, Brainstorm #26.)

2. **[DROP-SHOULD-ADD] Define ratification / document-milestone.** Add **Ratification** and **Document Milestone** to the Glossary; add an FR (or FR-17 consequence) for declaring section ratification and document-milestone state. Resolves the undefined-but-pervasive "ratified" term and gives SM-2/SM-4 a defined target. (Origin: Addendum §C, marked "for the PRD.")

3. **[DROP-SHOULD-ADD, small] Make the human↔AI evidence-standard symmetry explicit.** One line in Vision/Guardrails: the same grounding/evidence standard applies to AI proposals and human claims alike. (Origin: Brief §Solution, Brainstorm #5/#7.)

4. **[Optional/strengthen] Elevate transparency-as-defense** from FR-2 consequence to a named guardrail. (Origin: Brainstorm #14, Addendum §F.)

5. **[ADDENDUM/architecture] Flag two forward items** for the architecture doc: (a) reconcile sync-converge-by-default vs the PRD's async-leaning UJ-1; (b) carry the "constitution must be meta-converged, not hand-written" constraint into v2 design.

No high-severity drops found; the PRD is fit for downstream UX/architecture/epics consumption with the above adjustments.
