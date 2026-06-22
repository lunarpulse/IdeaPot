---
stepsCompleted: [step-01-document-discovery, step-02-prd-analysis, step-03-epic-coverage-validation, step-04-ux-alignment, step-05-epic-quality-review, step-06-final-assessment]
documentsIncluded:
  - prds/prd-IdeaPot-2026-06-20/prd.md
  - architecture.md
  - epics.md
  - ux-designs/ux-IdeaPot-2026-06-21/DESIGN.md
  - ux-designs/ux-IdeaPot-2026-06-21/EXPERIENCE.md
contextDocuments:
  - sprint-change-proposal-2026-06-22.md
  - research/technical-library-adoption-plan-research-2026-06-22.md
  - implementation-artifacts/investigations/codex-crate-reuse-investigation.md
  - implementation-artifacts/investigations/rustain-modelport-reuse-investigation.md
date: 2026-06-22
---

# Implementation Readiness Assessment Report

**Date:** 2026-06-22
**Project:** IdeaPot

## Step 1 — Document Discovery

**Status:** Complete · No duplicate-format conflicts · No missing required documents

### Documents Selected for Assessment

| Type | File | Size | Modified | Format |
|------|------|------|----------|--------|
| PRD | `prds/prd-IdeaPot-2026-06-20/prd.md` | 86 KB | 2026-06-21 | Whole |
| Architecture | `architecture.md` | 140 KB | 2026-06-22 | Whole |
| Epics & Stories | `epics.md` | 146 KB | 2026-06-22 | Whole |
| UX (Design) | `ux-designs/ux-IdeaPot-2026-06-21/DESIGN.md` | 51 KB | 2026-06-21 | Split |
| UX (Experience) | `ux-designs/ux-IdeaPot-2026-06-21/EXPERIENCE.md` | 53 KB | 2026-06-21 | Split |

### Context Documents (informational)

- `sprint-change-proposal-2026-06-22.md` (course-correction, today)
- `research/technical-library-adoption-plan-research-2026-06-22.md` (today)
- `implementation-artifacts/investigations/codex-crate-reuse-investigation.md`
- `implementation-artifacts/investigations/rustain-modelport-reuse-investigation.md`

### Flags Carried Forward

- **Possible mid-flight course-correction:** `architecture.md` + `epics.md` modified today and uncommitted; a sprint-change-proposal and technical-library research were created today. PRD/UX date from 2026-06-20/21. **Watch for stale-spec drift between the older PRD/UX and the freshly revised Architecture/Epics.**
- No standalone story files yet under `implementation-artifacts/`; stories are expected to live inside `epics.md`.

## Step 2 — PRD Analysis

**Source:** `prds/prd-IdeaPot-2026-06-20/prd.md` (read in full, 726 lines). FR IDs are global/stable and numbered FR-1…FR-46; NFRs NFR-1…NFR-7. The PRD records five reconciliation passes (architecture, UX, session-control, onboarding, consent-model/real-time) — important context for alignment checks.

### Functional Requirements (46 total — FR-1…FR-46, contiguous)

**§4.1 Document & Comment Canvas**
- **FR-1** — Import a BMAD output (via Adapter) as an Artifact to start a session; source ref retained; re-import = new version.
- **FR-2** — Anchor Comments to Artifact spans (span/author/timestamp; anchors survive applied changes; all Threads visible).
- **FR-3** — Real-time multiplayer commenting (no collision; others' comments without refresh; soft-real-time).
- **FR-34** — Rich-markdown & diagram rendering for document body **and** Comments via a single Shared Renderer; sanitized, no-script output; failed diagram → legible placeholder.
- **FR-43** — Comment-as-prompt generation (`@ai`/`/draft` populates target region; distinct hueless "✦ AI draft" Prompt card; distinct generation event; cold→direct, settled→change-proposal).

**§4.2 Async Clarification Loop**
- **FR-4** — Detect ambiguous Comments (`clarifying` vs `clarified`; model-based heuristic).
- **FR-5** — Iteratively clarify with the author on the Thread (Agent-attributed; async, non-blocking).
- **FR-6** — Infer & present Blast Radius before any Change Proposal; author can confirm/correct.

**§4.3 Batch Convergence & Change Proposals**
- **FR-7** — Open & collect a Convergence Round (only `clarified` Comments included).
- **FR-8** — Generate Source-Grounded Change Proposals (≥1 grounding ref or not emitted; causal chain recorded; intent-faithful, no scope creep).
- **FR-9** — Lock in approved author intent (locked proposal recorded; editing intent requires new proposal).

**§4.4 Variant Comparison & Conflict Resolution**
- **FR-10** — Detect conflicts among Comments/Proposals (surfaced, not silently merged).
- **FR-11** — Generate Variants for a conflict (each independently grounded; records which conflict).
- **FR-12** — Fact-grounded mediation (rooted in real references; recorded in DAG).

**§4.5 Voting & Weighted Consensus**
- **FR-13** — Vote for/against a Change Proposal using Vote Budget (attributed, recorded).
- **FR-14** — Pairwise vote on Variants (resolves to selected Variant → carried into apply/carry-over).
- **FR-15** — Finite Vote Budget per Round (default 5, resets each Round; concentration = intensity).
- **FR-16** — Compute Weighted Consensus Σ(approval×weight)/Σ(weight) vs Session Config threshold (default 75%); **retained as fragility/pseudo-consensus signal + deferred weighting seam, not the v1 pass/fail gate** (see FR-45).
- **FR-45** — **Convergence decision rule (consent model):** authority = outcome not person; source-inherited fail-closed eligibility; 1p1v in v1; settle on no-unresolved-reasoned-objection (dissent preserved even when overruled); 2/3-supermajority deadlock fallback; lazy-consensus on change-proposals only & suppressed during Clock-Freeze; quorum + rule params pinned at round-open.

**§4.6 Convergence State Machine**
- **FR-17** — Partial convergence: apply agreed, carry over disputed; always report agreed/disputed/will-apply.
- **FR-18** — Lazy Consensus (opportunity-based): silence = approval only after confirmed Delivery Receipt + elapsed active-window + positive quorum; 12h wall-clock is a backstop; unconfirmed delivery defers/escalates.
- **FR-19** — Reopen for localized re-divergence (section-scoped new Round; recorded).
- **FR-32** — Section Ratification + Document Milestone (Ratified Artifact); reopen un-ratifies; recorded.
- **FR-33** — Delivery-confirmed notification of pending items; append-only Delivery Receipt (distinct from presence); substrate for FR-18.
- **FR-44** — Region maturity (`cold`|`settled`) derived from events; settle only via explicit `RegionRatified`; post-settle changes route to change-proposal→vote; refines FR-32.

**§4.7 Provenance DAG**
- **FR-20** — Record every convergence event immutably (append-only; causal links).
- **FR-21** — Decision-archaeology traversal (any applied change → originating comments/variants/evidence/votes).
- **FR-22** — Record Ignored Warnings (record, not gate).
- **FR-31** — Preserve & export the DAG (machine-readable, lossless, reproduces transitions, preserves attribution).

**§4.8 Context Curator (minimal)**
- **FR-23** — Assemble relevance-scoped context for proposals (rooted in source refs; supplies relevance signal for FR-16).
- **FR-24** — Maintain individual/shared boundary as a permission boundary (respects source ACL; never surfaces unentitled context).

**§4.9 BMAD Adapter & Local Daemon**
- **FR-25** — Import BMAD outputs via the Adapter (no manual reformat; preserves source ref).
- **FR-26** — Source-inherited access boundaries (access inherited from source ACL, recorded).
- **FR-27** — Context acquisition via Local Daemon (bash/URL/git; attributable; within trust boundary).
- **FR-28** — Intelligence-tiered model routing (cheap=acquisition, frontier=digestion; by task type; per-invocation cost recorded as provenance fact).

**§4.10 Grounding Verification & Lifecycle**
- **FR-29** — Member verify/deprecate grounding resources; deprecation requires replacement + team consensus, recorded.
- **FR-30** — Capture new info from Comments as grounding traces (attributed, linked, recorded).

**§4.11 Session Control & Configuration**
- **FR-35** — View/manage Session Config from a per-session surface (same config the math uses; edits apply next Round; amendments recorded).
- **FR-36** — Pause/resume convergence automation (Clock-Freeze; default 2h time-box; opportunity-window doesn't elapse while paused; recorded).
- **FR-37** — Manage session input & source set (bounds daemon acquisition; re-import=new version; source ACL shown but not editable; recorded).

**§4.12 Onboarding & Instance Setup**
- **FR-38** — First-run onboarding / re-runnable Setup & Health view (**infrastructure-only, confers NO governance authority**; non-secret config recorded, secrets never).
- **FR-39** — LLM provider config + **non-billable** connectivity checks (keys in Secret Store, write-only; tier feeds FR-28; graceful degrade).
- **FR-40** — Acquisition credentials (git auth/PAT) in Secret Store; auth check; access stays source-inherited.
- **FR-41** — Host volume mounts: **read-only** allowlist, fail-closed, path-escape guarded; selectable into Input & Source Set.
- **FR-42** — MCP servers & skills registry; **v1 registers/surfaces availability; Agent invocation deferred** (forward-compat seam).

**§4.13 Real-Time Collaboration & Presence**
- **FR-46** — Real-time collaboration & presence (honest decaying region-level states; ephemeral, never in DAG; non-destructive optimistic conflict resolution, side-by-side preservation; "X is editing here"; pixel cursors deferred to v1.1).

### Non-Functional Requirements (7 total — NFR-1…NFR-7)
- **NFR-1** — Real-time responsiveness (soft-real-time comment propagation).
- **NFR-2** — Provenance integrity (append-only, tamper-evident; hash-chain + signed checkpoints + external anchoring).
- **NFR-3** — Observability (convergence state inspectable at any time).
- **NFR-4** — Determinism of state transitions (byte-identical replay from recorded ledger; CI-gated; model outputs replayed, never re-invoked).
- **NFR-5** — Graceful degradation (no silent failure; per-dependency degradation matrix: LLM provider, MCP server, host mount, Local Daemon, real-time transport).
- **NFR-6** — Accessibility (regulated-bones; **WCAG 2.1 AA**, automated a11y gate = 0 violations on key flows; keyboard-complete incl. DAG canvas; never color-alone; generative/async + presence-announcement obligations).
- **NFR-7** — Real-time propagation performance (P95 ≤ 500ms comment/vote, ≤ 750ms vote-result, reconnect ≤ 2s; capacity ~50 active/100 degraded editors, ~100 observers, ~500 conns/server; correctness counter-metrics: dropped-event < 0.1%, **zero presence leakage into DAG**).

### Additional Requirements / Constraints
- **Non-Goals (§5):** no AI delegate/representation; no hyper-reactive editing; no rank-based owners/approval gates; no unanimity gate; not general co-authoring; not large-population deliberation.
- **Guardrails:** Safety (no hallucinated proposals, intent fidelity); Privacy (source-inherited access, trust-boundary processing, **secret custody — secrets never in DAG**, read-only mounts); Cost (tiered routing, per-Round cost ceiling, cost-as-fact, batching); Evidence/Fairness/Transparency (symmetric evidence standard, quant+qual dual track, transparency-as-defense).
- **Integration/Platform:** BMAD outputs; git/URL/wiki sources; provider-agnostic LLM routing; authenticated Web client ↔ Local Daemon bridge; hybrid web UI + Local Daemon; OSS core + hosted + self-hosted.
- **Success Metrics:** SM-1 trust retention (existential), SM-2 end-to-end convergence to Ratified, SM-3 time-to-consensus, SM-4 provenance completeness, SM-5 anti-capture; counter-metrics SM-C1 (suggestion volume), SM-C2 (apply rate).
- **Open Questions (§8):** all 10 resolved (in discovery or architecture). No open blockers carried.

### PRD Completeness Assessment (initial)
- **Strong.** Glossary-anchored vocabulary, globally-stable FR IDs, testable consequences per FR, explicit MVP in/out-of-scope lists, resolved open questions, and architecture/UX cross-references throughout. This is an unusually traceable PRD.
- **Watch items carried into coverage validation:**
  1. **FR-16 ↔ FR-45 tension** is reconciled *in prose* (75% threshold demoted to a fragility signal; consent rule is the real gate). Epics must implement **FR-45 as the gate** and **FR-16 as a signal/seam** — not the reverse. High-risk for an implementer to get backwards.
  2. **Deferred-but-seam items** (FR-42 MCP invocation, FR-16 explicit weighting, FR-44 auto-maturity) must appear in epics as *seams shipped / behavior deferred*, not dropped or fully built.
  3. **46 FRs + 7 NFRs** is a large surface; Step 3 must confirm every FR maps to at least one epic/story and that the recently-revised `epics.md`/`architecture.md` (today's edits) didn't drop any.

## Step 3 — Epic Coverage Validation

**Source:** `epics.md` (read in full: Requirements Inventory §lines 23–235, FR Coverage Map §lines 186–233, Epic List §lines 237–283, 57 stories §lines 317–1636). The epics document contains an **explicit FR Coverage Map** plus per-epic "FRs covered" declarations plus per-story FR tags — a 3-way internal cross-check that I validated for consistency.

### Coverage Method
Three independent sources inside `epics.md` were cross-checked against the PRD's 46 FRs:
1. The **FR Coverage Map** table (FR → owning epic).
2. Each **Epic's "FRs covered"** line in the Epic List.
3. The **57 story headings** and their inline FR tags.
All three agree. No FR is claimed in one place and absent in another.

### Coverage Matrix (FR → Epic → backing story)

| FR | Epic(s) | Backing story | Status |
|----|---------|---------------|--------|
| FR-1 | E1 | 1.8 Import BMAD artifact | ✓ |
| FR-2 | E1 | 1.9 Anchor comment | ✓ |
| FR-3 | E3 | 3.1 Real-time transport | ✓ |
| FR-4 | E5 | 5.6 Async Clarification | ✓ |
| FR-5 | E5 | 5.6 Async Clarification | ✓ |
| FR-6 | E5 | 5.6 (blast radius) | ✓ |
| FR-7 | E6 | 6.1 Open a Round | ✓ |
| FR-8 | E6 | 6.2 Change Proposals | ✓ |
| FR-9 | E6 | 6.3 Lock author intent | ✓ |
| FR-10 | E6 | 6.4 Conflicts/Variants | ✓ |
| FR-11 | E6 | 6.4 Conflicts/Variants | ✓ |
| FR-12 | E6 | 6.5 Mediation | ✓ |
| FR-13 | E7 | 7.2 Vote | ✓ |
| FR-14 | E7 | 7.2 Pairwise vote | ✓ |
| FR-15 | E7 | 7.1 Vote Budget | ✓ |
| FR-16 | E8 | 8.3 Weighted-consensus fragility signal | ✓ *(signal/seam, per FR-45)* |
| FR-17 | E7 | 7.4 Partial convergence | ✓ |
| FR-18 | E8 | 8.2 Lazy Consensus | ✓ |
| FR-19 | E8 | 8.4 Reopen | ✓ |
| FR-20 | E1 | 1.9 / ledger (1.3a) | ✓ |
| FR-21 | E10 | 10.1 DAG canvas | ✓ |
| FR-22 | E10 | 10.2 Ignored Warnings | ✓ |
| FR-23 | E5 | 5.5 Context Curator | ✓ |
| FR-24 | E5 | 5.5 (ACL boundary) | ✓ |
| FR-25 | E1 | 1.8 BMAD Adapter | ✓ |
| FR-26 | E3 | 3.4 Source-inherited access | ✓ |
| FR-27 | E5 | 5.3 Acquisition | ✓ |
| FR-28 | E5 | 5.4 Tiered routing + cost-as-facts | ✓ |
| FR-29 | **E6 + E9** | 6.6 verify-predicate / 9.1 deprecate→replace | ✓ *(split: mechanism vs lifecycle)* |
| FR-30 | E9 | 9.2 Comment-sourced grounding traces | ✓ |
| FR-31 | E10 | 10.3 Preserve & export | ✓ |
| FR-32 | E7 | 7.5 Section Ratification + Milestone | ✓ |
| FR-33 | **E3 + E8** | 3.5 delivery infra / 8.2 consumption | ✓ *(split: infra vs consumption)* |
| FR-34 | E1 | 1.6 Shared Renderer | ✓ |
| FR-35 | E11 | 11.1 View/manage Session Config | ✓ |
| FR-36 | **E8 + E11** | 8.2 clock-freeze mechanism / 11.2 control surface | ✓ *(split: mechanism vs view)* |
| FR-37 | E11 | 11.3 Input & Source Set | ✓ |
| FR-38 | E4 | 4.1 Onboarding wizard | ✓ |
| FR-39 | E4 | 4.3 LLM provider config | ✓ |
| FR-40 | E4 | 4.4 git/PAT credentials | ✓ |
| FR-41 | E4 | 4.5 Host volume mounts | ✓ |
| FR-42 | E4 | 4.6 MCP/skills registry (invocation deferred) | ✓ |
| FR-43 | E5 | 5.7 Comment-as-Prompt | ✓ |
| FR-44 | E8 | 8.1a/b Region maturity (writer) | ✓ |
| FR-45 | E7 | 7.3 Consent decision rule | ✓ |
| FR-46 | E3 | 3.2/3.3 Presence + non-destructive conflict | ✓ |

### Missing Requirements
**None.** All 46 FRs (FR-1…FR-46) have an owning epic *and* a backing story. No critical or high-priority gaps.

### FRs in epics but not in PRD
**None.** The epics' Requirements Inventory reproduces the PRD's 46 FRs verbatim in intent; no invented requirements.

### NFR placement
All 7 NFRs are explicitly placed (epics.md line 235): NFR-2/3/4 → E1 (+ NFR-2 export integrity in E10); NFR-1/7 → E3; NFR-5 → E4 + cross-cutting; **NFR-6 enforced per-epic with the floor + 0-violation CI gate set in E1.** No NFR is orphaned.

### Observations carried forward (not gaps — for Steps 4–6)
- **Sectioning nuance (cosmetic, not a gap):** epics.md groups **FR-45 and FR-46 both under a "§4.13" heading**, whereas the PRD places FR-45 under §4.5 (Voting). The requirement text is intact and correctly covered (FR-45→E7, FR-46→E3); only the section label differs. Worth a one-line correction for tidiness, not a blocker.
- **Three deliberate split-FRs** (FR-29, FR-33, FR-36) are split *mechanism vs consumption* across two epics each — intentional and clearly annotated. Story authoring must keep both halves; the epics already register cross-epic gates (`delivery_fault_seam_shared`, region-fixture back-edge) to enforce this.
- **FR-16/FR-45 reconciliation is correctly reflected:** FR-16 is placed as the *fragility signal + deferred weighting seam* (E8/8.3), and FR-45 (consent rule) is the actual gate (E7/7.3). The earlier-flagged "could be implemented backwards" risk is **mitigated in the epics** — the ordering puts the consent rule (E7) before the weighting signal (E8), and 8.3 is explicitly labeled "fragility signal." Good.
- **E2 (Constitution Interpreter) carries no numbered FR** — it is explicitly a substrate-proving epic realizing architecture D33 and underpinning FR-16/35/45. This is declared, not an accidental orphan.
- **Architecture (AR-1…AR-12) and UX (UX-DR1…UX-DR33) requirements are folded into the epics' Requirements Inventory** — strong forward-traceability into Steps 4–5.

### Coverage Statistics
- **Total PRD FRs:** 46
- **FRs covered in epics:** 46
- **Coverage percentage:** **100%**
- **NFRs placed:** 7 / 7 (100%)
- **Missing FRs:** 0
- **Extraneous FRs (in epics, not PRD):** 0
- **Stories defined:** 57 across 11 epics

## Step 4 — UX Alignment Assessment

### UX Document Status
**Found.** Two complementary spines (not duplicates):
- `EXPERIENCE.md` — behavioral contract (IA, voice, component/state patterns, accessibility floor, epistemic/trust patterns, region maturity, real-time, presence, conflict, 6 Key Flows). Authority for behavior/states/a11y.
- `DESIGN.md` — visual contract (brand, colors w/ light+dark registers, typography, layout/spacing, elevation, shapes, components, Do's/Don'ts). Authority for visual/contrast targets.

Both are `final`. The epics already extract them as **UX-DR1…UX-DR33** first-class requirements with testable ACs.

### A. UX ↔ PRD Alignment — ✅ Strong
- **User journeys map 1:1.** EXPERIENCE Key Flows 1–3 reproduce PRD UJ-1/UJ-2/UJ-3 with the same personas verbatim (Daniel/tech-lead, Priya/overruled-by-evidence, Mina/async-junior). Flow 4 realizes FR-36 (clock-freeze), Flow 5 realizes §4.12/FR-38–42 (operator onboarding, no authority), Flow 6 realizes FR-43/44/46 (co-presence → generation → conflict → ratification).
- **UX requirements trace to PRD FRs:** UX-DR32/3→FR-34; UX-DR15/16→FR-43; UX-DR18→FR-44; UX-DR17/19→FR-46; UX-DR24→FR-33; UX-DR25→FR-35; UX-DR10→FR-36; UX-DR26→FR-38; UX-DR14→FR-39/40; UX-DR9→FR-21; UX-DR31→NFR-6. No UX requirement lacks a PRD home; no PRD FR lacks a UX surface where one is implied.

### B. UX ↔ Architecture Alignment — ✅ Strong
The architecture contains an explicit **UX Reconciliation (2026-06-21)** section that folds the spines back in, all additive:
- **D35 `ContentRenderPort`** (server-side markdown→sanitized HTML + diagram→static SVG, no script exec) ↔ **UX-DR32** Shared Renderer. ✓
- **D45** SSE-down/POST-up transport + ephemeral/durable frame separation ↔ **UX-DR29** honest connection/optimistic states + **UX-DR17** ephemeral presence. ✓
- **D46** block-level optimistic concurrency, non-destructive (losing edit preserved side-by-side) ↔ **UX-DR19** reconciliation card. ✓
- **D43** region maturity (cold|settled fold) ↔ **UX-DR18** region-maturity/ratify-invite. ✓
- **D42** generation pipeline (replay-as-fact, machine-asserted) ↔ **UX-DR15/16** prompt-card/provenance-pill. ✓
- **NFR-6** ↔ EXPERIENCE Accessibility Floor + **UX-DR31**; the architecture explicitly delegates contrast authority to DESIGN.md and a11y-behavior authority to EXPERIENCE.md, with a 0-violation CI gate. ✓
- **No UI component is unsupported by the architecture**, and no architectural decision contradicts a UX ruling. The architecture's own conclusion (line 711) — "architecture ↔ PRD ↔ UX remain consistent through FR-1..46 + NFR-7" — is corroborated by this independent check.

### Alignment Issues
**None material.** The three-way consistency is exemplary and self-documented.

### Warnings (minor / documentation-hygiene — non-blocking)
1. **`architecture.md` validation section is internally stale about its own precondition.** The Architecture Validation header (line 632) still reads "against the PRD (FR-1..32, NFR-1..5)" while the body validates FR-1..46 + NFR-1..7; the **Gap Analysis (line 661)** and **Readiness Assessment (line 769)** still assert "run a PRD reconciliation pass before generating epics" as a *pending precondition*. **In fact that precondition is already satisfied** — the PRD §0 carries five reconciliation notes and FR-18/FR-28/FR-33 already reflect D9/D28, with constitution-as-data (D33) present — and epics were generated on the reconciled PRD. *Recommendation:* update those three stale lines so the handoff doesn't read as if a blocking precondition is still open. **Impact: cosmetic; does not affect implementability.**
   - ✅ **RESOLVED 2026-06-22.** Header corrected to D1–D48 / FR-1..46 / NFR-1..7 (+ dated scope note); Gap-Analysis, carryover precondition, Readiness precondition, and "first priority" line all annotated **RESOLVED** (strikethrough-and-resolve, originals retained for provenance — Winston's no-deletion discipline).
2. **EXPERIENCE.md prose predates the FR-45 consent-model reconciliation in two spots.** "Inspiration & Anti-patterns" (line 302) and Flow 1 step 5 frame consensus as "weighted and thresholded (default 75%, settable)" / "visible Weighted Consensus level per section (FR-16/32)." Post-FR-45, the 75% threshold is a **displayed fragility signal**, not the pass/fail gate (the gate is consent/reasoned-objection). The displayed per-section weighted % is still correct *as a signal* (and the consent/objection model IS present in UX-DR6 dual-bar, UX-DR27 `a`/`o` approve/object, UX-DR18 ratify-invite), so this is a **wording nuance, not a contradiction**. *Recommendation:* a light copy pass so the spine doesn't imply "threshold = gate." **Impact: cosmetic.**
   - ✅ **RESOLVED 2026-06-22.** Both spots reworded to "consent decides; weighted % is a displayed fragility signal" (Sally's drop-in copy, anchored to FR-45/UX-DR6/UX-DR27). A grep sweep of EXPERIENCE.md/DESIGN.md confirmed the remaining "threshold/75%" mentions are legitimate (they describe the *editable Session Config knob*, not a gate). **Bonus catch fixed in the same pass:** the Lazy-Consensus backstop window was mislabeled **2h** (should be **12h** per PRD/architecture/epics; the 2h is the Clock-Freeze pause) — corrected and the two knobs disambiguated.
3. **PRD does not yet mention the 2026-06-22 library-adoption fold (D47/D48, codex-rs + rustain).** This is **by design** — the fold is pure "how" (daemon-side vendoring behind ports, off the replay path, additive, no FR change), which the PRD §0 explicitly delegates to the architecture. The architecture (D47/D48 + Library-Adoption Reconciliation) and epics (Design Note line 299, story 5.3b, `license_header_notice` gate) reflect it consistently. **Not a gap** — recorded so it isn't mistaken for one. This also **resolves the Step-1 "stale-spec drift" flag**: today's architecture/epics edits are a *completed* reconciliation, not dangling drift.

## Step 5 — Epic Quality Review

**Source:** all 57 stories across 11 epics in `epics.md` (read in full, lines 317–1636), validated against create-epics-and-stories standards. Two `bmad-party-mode` adversarial review passes (epic-structure + story-level) are documented in the epics doc itself (lines 287–313).

### Best-Practices Compliance Checklist (whole-document)
| Check | Result |
|-------|--------|
| Epic delivers user value | ✅ 10/11 (E2 is a transparent, justified substrate epic — see 🟡#1) |
| Epic can function independently (no forward epic deps) | ✅ Forward-only flow E1→…→E9, E10 reads back, E11 surfaces E8; verified |
| Stories appropriately sized | ✅ Active splitting discipline (1.1a/b, 1.3a/b, 1.5a/b, 1.7a/b, 5.1a/b/c, 8.1a/b, +5.3b) |
| No forward dependencies | ✅ **Resolved 2026-06-22** — the one soft forward-reference (Story 5.6 AC4) refit to an E5-testable AC + a `TRACE-FWD[5.6→6.x→9.2]` checked edge; see 🟡#2 |
| DB tables created when needed | ✅ Exemplary — each `migrations/NNNN` created in the story that first needs it; no upfront "create all tables" |
| Clear acceptance criteria | ✅ Given/When/Then throughout, specific + measurable, with error/degradation paths |
| Traceability to FRs maintained | ✅ Every story FR-tagged; every epic maps FR/NFR/UX-DR/AR |
| Starter-template story (architecture requires one) | ✅ Story 1.1a = workspace scaffold (cargo-leptos→workspace, deny-sets, toolchain, .sqlx, xtask) = Epic 1 Story 1 |
| Greenfield setup discipline (scaffold + CI early) | ✅ Scaffold 1.1a, fail-closed CI gate registry 1.1b, golden/determinism gates 1.2 — all front-loaded |

### 🔴 Critical Violations
**NONE.** No zero-value technical epic that isn't justified; no forward dependency breaking epic independence; no epic-sized stories.

### 🟠 Major Issues
**NONE.** Acceptance criteria are specific, testable, and cover error/edge/degradation conditions. Notably, nearly every gate-bearing story carries an **anti-vacuous positive control** (mutation test / differential control) — a discipline most projects lack entirely, and the single biggest defense against false-green readiness.

### 🟡 Minor Concerns (polish, not blockers)
1. **Epic 2 (Constitution Interpreter) is a substrate-only epic with no numbered FR.** Per strict standards a non-user-value epic is a deviation. **However it is transparently labeled** ("the one epic with no direct user-facing FR — substrate-proving"), architecturally load-bearing (D33, "the #1 architectural boundary"), its golden `folded==pinned` self-check is a consumer-independent proof, and the alternative (folding into E7) was explicitly considered and rejected by the architect. *Optional improvement:* give it a thin user-observable face (e.g., "a Member can view the active governing rules") so it reads as value-delivering. **Acknowledged, defended deviation — not an oversight.**
   - ✅ **RESOLVED 2026-06-22 — as labeled substrate (John/Winston/Murat over Sally's dissent).** Epic 2's List entry + section now explicitly state "intentional substrate epic, no direct FR by design, not a coverage gap," naming the consuming FRs (FR-16/45 via E7/E8, FR-35 via E11); the user-facing rules-viewer was **considered and declined** as a false requirement. Sally's "view active governing rules" window is parked as a deferred candidate for a future admin/audit epic.
2. **Story 5.6 (Async Clarification) AC4 has a soft forward reference.** "...that answer is visibly carried into the resulting proposal's causal chain / grounding (the FR-30 promotion path, **Story 9.2**)." Proposals don't exist until E6 and grounding-trace promotion until E9, so AC4 cannot be *fully verified inside E5*. The story's core (detect / clarify / infer Blast Radius) is independently completable. *Recommendation:* make the E5-testable assertion the AC (the clarification answer is **recorded and attributed to the comment**), and demote "carried into the proposal's causal chain" to a forward traceability note verified in E6/E9. **The only forward-reference smell in the entire set** — and the authors already proved they hunt these (Story 6.0 exists solely to resolve a 6.2→6.6 forward dep).
   - ✅ **RESOLVED 2026-06-22 (party-mode John + Murat).** Story 5.6 AC4 refit: the E5-testable assertion (answer **recorded against + attributed to its originating comment**: author + comment id + timestamp, as a first-class clarification record) is now the acceptance gate, with positive + anti-vacuous-negative (missing/mismatched link → rejected) controls. The proposal-causal-chain claim is demoted to a checked cross-epic edge `TRACE-FWD[5.6→6.x→9.2]` (verified in 6.2/9.2, **not** an E5 gate), registered in the Story-1.1b gate registry.
3. **Epic 1 front-loads 8 "platform engineer" enabler stories (1.1a–1.5b) before the first user-visible outcome (~1.6 renderer / 1.8 import / 1.9 comment).** Justified by the determinism-substrate-first mandate (AR-1/AR-3) and the epic closes on a real import→read→comment→recorded loop. The related **"late behavioral learning" risk** is already recorded (epics lines 313) with a **user ruling (2026-06-22) to keep the feature-complete order** and adopt the in-Epic-7 trust-loop-close + 7.5 undo/receipt mitigations. **Informational — already adjudicated by you.**
4. **Within-Epic-8 sequencing nuance.** Numbering puts 8.1a (region maturity, self-advancing clock) before 8.2 (lazy consensus + clock-freeze), but the body mandates **"freeze-first within the epic"** (8.2's kill-switch must land no later than 8.1a's self-advancing clock — "kill-switch before autonomy"). The constraint is explicitly flagged in-line, but the a/b numbering could mislead. *Recommendation:* carry an explicit ordering note into the sprint plan so 8.2's freeze is scheduled before/with 8.1a.
   - ✅ **RESOLVED 2026-06-22 (party-mode John + Winston + Murat).** Reconciled **without a renumber** (evidence: `8.1a`/`8.1b` are load-bearing cross-references — Story 3.3 seam-flip, the 5.7↔8.1b region-fixture back-edge, the Design Notes — so a renumber would ripple across two documents). Instead: a **build-order invariant** added to the Epic 8 intro + a **BLOCKED-BY 8.2** annotation on Story 8.1a + a strengthened 8.2 AC making wrong-order **structurally unbuildable** (freeze-state as a *required injected input*, fail-closed default `unknown freeze-state == FROZEN`, and a `freeze_before_autonomy` CI build-order meta-test that reds if a self-advancing timer resolves without the freeze seam). Gate registered in the Story-1.1b registry.

### Notable strengths (evidence the planning is implementation-ready)
- **Forward-dependency hygiene is actively engineered**, not assumed: Story 6.0 exists only to dissolve a 6.2→6.6 forward dep; cross-epic obligations are expressed as *back-edges* (8.1a conforms to 5.7's golden fixture; E8/E11 reuse E3's `delivery_fault_seam_shared`).
- **"Born-early seams" prevent late retrofits:** `clock.freeze()` (1.3b), `region_routing` stub (3.3 → flipped in 8.1a), `IdentityPort` (1.5a → OIDC in 4.1), wire reserved provenance/cost/source fields (1.5a) — so E10/E11 are *features, not migrations*.
- **Suppression gates require differential positive controls** ("prove it passes without the fault, fails with it") — 4.6 refuses-to-invoke, 5.1c replay-never-recalls, 8.2 silence≠yes, 8.3 float-deny, 11.2 frozen-window.
- **Trust-protection ships in the same epic as the risk it neutralizes** (kill-switch FR-36 rides with lazy-consensus FR-18 in E8; redaction canary is gate-1 of E5).
- **The library-adoption fold (D47/D48) is woven into existing stories as implementation notes** (1.1a scaffold + license gate, 4.2 keyring, 4.3 catalog+probe, 5.1a/c ModelPort vendoring, 5.3/5.3b sandbox+authorizer, 5.4 cost) with exactly **one new forward-only story (5.3b)** — no disruption to the dependency flow.

## Summary and Recommendations

### Overall Readiness Status

## ✅ READY FOR IMPLEMENTATION

The IdeaPot planning artifacts are, by a clear margin, the most traceable and internally cross-checked set I'd expect to bring to a Phase-4 gate. Every Functional Requirement has an owning epic and a backing story; every NFR has an architectural home; UX, PRD, and Architecture are mutually consistent and self-document that consistency; and the epics/stories carry active forward-dependency hygiene, story-sizing discipline, migration-when-needed timing, and anti-vacuous test gates. **Nothing found in this assessment blocks the start of implementation.**

### Issue Tally
| Severity | Count | Categories |
|----------|-------|-----------|
| 🔴 Critical | **0** | — |
| 🟠 Major | **0** | — |
| 🟡 Minor | **7** (6 ✅ resolved 2026-06-22 · 1 open) | UX/doc-hygiene (3) · Epic-quality (4) |

> **Resolution status (2026-06-22):** 6 of 7 folded into the artifacts via two party-mode rounds — #1 Story 5.6 AC4, #2 Epic 8 freeze-order, #3 architecture.md staleness, #4 EXPERIENCE.md consent copy (+ a bonus 12h backstop-window correction), #5 Epic 2 (resolved as labeled substrate), #6 FR-45/46 sectioning. **1 open: #7** — commit the reconciled set as a clean baseline (Winston's recommended two-commit split: reconciliation-baseline, then polish-diff). This is a user action, not a doc edit.

- **Documents:** 4 primary + 2 UX spines, no duplicate-format conflicts, no missing required docs.
- **FR coverage:** 46/46 (100%). **NFR placement:** 7/7. **Stories:** 57 across 11 epics. **Extraneous (in-epics-not-PRD) FRs:** 0.

### Critical Issues Requiring Immediate Action
**None.** There are no blockers. Proceed to implementation; address the minor items opportunistically (none gate the first sprint).

### Recommended Next Steps (all minor / non-blocking — do during early sprints, not before)
1. ~~**Refit Story 5.6 AC4**~~ ✅ **DONE 2026-06-22** — refit to an E5-testable AC (answer recorded + attributed to its comment, with positive + anti-vacuous-negative controls); proposal-causal-chain demoted to the checked `TRACE-FWD[5.6→6.x→9.2]` edge (E6/E9), registered in the gate registry.
2. ~~**Add an explicit ordering note for Epic 8**~~ ✅ **DONE 2026-06-22** — build-order invariant + BLOCKED-BY 8.2 annotation + structurally-unbuildable enforcement (required injected freeze-state, fail-closed `unknown==FROZEN`, `freeze_before_autonomy` CI meta-test). No renumber (kept the load-bearing 8.1a/8.1b ids).
3. ~~**Update stale lines in `architecture.md`**~~ ✅ **DONE 2026-06-22** — validation header corrected to D1–D48 / FR-1..46 / NFR-1..7 (+ dated scope note); the Gap-Analysis "PRD back-propagation pending", the carryover precondition, the Readiness precondition, and the "first priority" line all annotated **RESOLVED** (PRD §0 reconciliations; FR-18/28/33 reflect D9/D28/D33; epics generated against the reconciled PRD). *Method:* Winston's discipline — header corrected-in-place + footnote; log lines strikethrough-and-resolved, **never deleted**, no regex sweeps.
4. ~~**Copy pass on `EXPERIENCE.md`**~~ ✅ **DONE 2026-06-22** — Spot A (Inspiration/Anti-patterns) and Spot B (Flow 1 step 5) reworded to "consent decides; weighted % is a displayed fragility signal" (Sally's drop-in copy, anchored to FR-45/UX-DR6/UX-DR27). **Bonus catch corrected:** EXPERIENCE.md §Session-Control listed the *Lazy-Consensus backstop window* default as **2h** — wrong; PRD/architecture/epics all say **12h** (the 2h is the Clock-Freeze pause). Fixed both occurrences + disambiguated the two knobs.
5. ~~**(Optional) Epic 2 face**~~ ✅ **RESOLVED 2026-06-22 — as labeled substrate (NOT a manufactured FR), per John/Winston/Murat over Sally's dissent.** Epic 2's List entry + section now state it is an **intentional substrate epic with no direct FR by design**, its value surfacing through FR-16/FR-45 (E7/E8) and FR-35 (E11); the user-facing rules-viewer was explicitly **considered and declined** (a false requirement). *(Sally's "view active governing rules" window is recorded as a deferred candidate should a real job for rules-legibility attach to a future admin/audit epic.)*
6. ~~**(Housekeeping) FR-45/46 sectioning**~~ ✅ **DONE 2026-06-22** — FR-45 relocated from the epics "§4.13" group to **§4.5** (matching the PRD), with a dated relocation note; FR-46 correctly remains the sole §4.13 entry. Coverage was always intact; this fixes the label.

### Pre-Implementation Confirmation (already satisfied — noted so it isn't re-litigated)
- The architecture's own **"run a PRD reconciliation pass before generating epics"** precondition is **met**: the PRD carries five §0 reconciliation notes and FR-18/FR-28/FR-33 already reflect D9/D28, with constitution-as-data (D33) present; epics were generated against the reconciled PRD. (Recommendation #3 only updates the architecture's stale self-description of this.)
- Today's (2026-06-22) `architecture.md` + `epics.md` edits and the `sprint-change-proposal-2026-06-22.md` are a **completed** library-adoption course-correction (D47/D48), consistently reflected across architecture and epics — **not** dangling drift. Note these are currently **uncommitted** in git; consider committing the reconciled set before sprint 1 so implementation starts from a clean, recorded baseline.

### Final Note
This assessment identified **7 issues across 2 categories — all minor, with 0 critical and 0 major.** None block implementation. **As of 2026-06-22, 6 of 7 are resolved** — folded into `epics.md`, `architecture.md`, and `EXPERIENCE.md` across two party-mode rounds (John/Winston/Murat/Sally), plus a bonus 12h backstop-window correction caught during the EXPERIENCE.md pass. **1 remains open: #7** — committing the reconciled set as a clean baseline (a user action; Winston recommends a two-commit split — reconciliation-baseline then polish-diff). The planning is **READY**; the only remaining item is the baseline commit. You may proceed to Phase 4.

---
**Assessment date:** 2026-06-22
**Assessor:** Implementation Readiness workflow (`bmad-check-implementation-readiness`), acting as Product Manager / requirements-traceability reviewer
**Artifacts assessed:** PRD `prd.md` · `architecture.md` (D1–D48) · `epics.md` (11 epics / 57 stories) · UX `DESIGN.md` + `EXPERIENCE.md`

