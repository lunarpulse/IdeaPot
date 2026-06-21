# PRD Quality Review — IdeaPot

*Reviewed: 2026-06-20 · Rigor calibration: medium (personal build blueprint, chain-top — feeds UX → architecture → epics). `[ASSUMPTION]` tags and architecture-deferred open questions are intentional and not penalized unless a deferral is unsafe for downstream work.*

## Overall verdict

**Gate: PASS-WITH-FIXES.** This is a genuinely strong PRD with a real thesis ("from generating to deciding"), two governing principles that visibly shape every feature, crisp MVP boundaries, and FRs that carry testable consequences rather than adjectives. Glossary discipline, FR↔UJ↔SM traceability, counter-metrics, and Assumptions-Index roundtrip are all in good shape — better than most. What's at risk is a small set of fixable gaps that bite downstream: the word **"ratified"** is load-bearing (it appears in all three UJs and the *primary* success metric SM-2) yet is undefined and unmapped to the `agreed`/`applied` state vocabulary; and the **Lazy Consensus 2-hour default** sits in unacknowledged tension with the cross-timezone async use case that the PRD itself markets (UJ-3, Daniel's two-timezone team). Neither is critical, but both should be closed before UX/architecture consume the doc. No critical findings.

## 1. Decision-readiness — strong

Decisions are stated as decisions, not buried. The discovery loop is closed visibly: §8 carries six `RESOLVED` open questions with their landing values (2h window, 75% threshold, 5-vote budget) and two genuinely-open items (web↔daemon transport/auth #5, grounding sufficiency bar #8) explicitly handed to the architect. Trade-offs are named with what was given up — "silence over hallucination" (FR-8), "trust > availability" (NFR-5), "pairwise comparison (higher reliability than absolute scoring)" (§4.4), "relevance and evidence-weighting replace hard owner gates" (§5). The single `[NOTE FOR PM]` (§6.2, Refuter Agent "high quality-leverage; revisit early in v2") lands at a real tension, not a safe checkpoint. This is not a PRD that smoothed everything to neutral.

### Findings
- **medium** Lazy Consensus default vs. core async use case is unreconciled (§4.6 FR-18, Glossary, UJ-3) — Lazy Consensus auto-approves a Member's silence after a **2-hour** window, but the product's headline differentiator is *cross-timezone async convergence* (UJ-1 "his 5-person team spans two time zones"; UJ-3 "Mina works while the rest of the team sleeps"). A teammate offline for a normal 8-hour sleep cycle would have items auto-approved on their behalf — the opposite of "Mina is heard." It is configurable (so not broken), but the default and the tension are never surfaced. *Fix:* add a `[NOTE FOR PM]` at FR-18 acknowledging the window-vs-timezone interaction, and note that distributed teams will likely raise the default; consider whether Lazy Consensus should be scoped to *non-disputed* items only or whether a per-Member "away" state suppresses lazy-approval.

## 2. Substance over theater — strong

No furniture detected. The Vision (§1) is IdeaPot-specific and could not swap into another PRD — it names the exact manual loop being replaced ("run a workflow locally, paste into Confluence, hold a meeting, hand-collect comments, re-feed an AI"). The three personas (Daniel/Priya/Mina) each drive distinct mechanics: Daniel → no-meeting batch loop, Priya → evidence-over-rank Weighted Consensus, Mina → async clarification + Vote Budget. None is decorative, and the count (3) is under the four-persona theater line. NFRs are product-specific (provenance integrity, determinism of state transitions, graceful-degradation-without-fabrication) rather than copied "must be scalable/secure" boilerplate. The "Why Now" section cites a concrete external signal (≈98% more merged PRs, review time up ≈91%) rather than generic AI hype.

### Findings
- *(none material)*

## 3. Strategic coherence — strong

The PRD has a clear thesis and bets on it. The two principles in §1 — "trust is the scarce resource" and "organizational power is neutralized by structure, not policy" — are not slogans; they recur as enforced behavior (FR-8 no-grounding-no-proposal, FR-16 Weighted Consensus, §5 no rank-based owner gates, NFR-5 trust>availability). Feature ordering follows the thesis (the trust-earning core loop ships; Devil's Advocate/Refuter/Constitution defer to v2 precisely because "core loop must earn trust first"). Success Metrics validate the thesis rather than measuring activity: SM-1 is trust *retention* (existential), SM-5 is anti-capture in practice — these are quality metrics, not DAU/MAU. Counter-metrics SM-C1 (don't maximize suggestion volume) and SM-C2 (don't maximize apply rate) are present and correctly counterbalance SM-3/SM-2.

### Findings
- **low** SM coverage thin on two core mechanisms (§7) — Vote Budget intensity (FR-13–15) and Lazy Consensus (FR-18) — both central to the anti-capture/async thesis — are not tied to any Success Metric. SM-5 covers evidence-weighting (FR-16) but not intensity-signaling or async-fairness. Acceptable for a personal blueprint, but a metric on "async contributions surviving to ratified" would directly validate UJ-3. *Fix:* optional — consider an SM for async-contribution survival, or note explicitly that these are validated only qualitatively in MVP.

## 4. Done-ness clarity — adequate (strong on structure, two fuzzy edges)

Every FR has an actor (mostly "A Member can…" / "The system can…" / "The Synthesizer can…"), a capability, and a `Consequences (testable)` block — this is the dimension the PRD invests most in, and it largely pays off. Negative/safety consequences are explicit and verifiable ("a proposal that cannot be grounded is **not emitted**", "Anchors survive subsequent applied Change Proposals — re-anchor or mark stale, never silently drop", "Editing a locked Proposal's intent requires a new Proposal"). State terms are quoted (`clarifying`, `agreed`, `disputed`) which helps story authors.

Two soft spots are inherent to AI features and partly deferred, but worth flagging: FR-4 hinges on "sufficiently clear to act on" with no bound on the ambiguity threshold (note: OQ-8 defers the *grounding* sufficiency bar for FR-8, but the *clarity* threshold for FR-4 is not explicitly deferred anywhere); and FR-23 asks for "on-target proposals" / context "rooted in the Artifact's source references" — testable on the fabrication side, fuzzy on the "on-target" side (the `[ASSUMPTION]` that relevance may be coarse softens this).

### Findings
- **low** FR-4 ambiguity threshold unbounded and not explicitly deferred (§4.2) — "sufficiently clear to act on" has no acceptance bound and isn't routed to an open question. *Fix:* either add a one-line `[ASSUMPTION]` that the clarity bar is model-judgment, refined post-MVP (mirroring FR-23), or fold it into OQ-8.
- **low** Vote Budget dynamic-change semantics undefined (§4.5 FR-15, Glossary) — Glossary says Session Config is "Settable, including dynamically during a session," but FR-15 doesn't state what happens to already-cast votes if the per-Round budget is lowered mid-Round (do over-allocations get clamped, refunded, or grandfathered?). Edge case, but it's a real concurrency/UX decision. *Fix:* one consequence line, or a `[NOTE FOR PM]`.

## 5. Scope honesty — strong

Omissions are explicit and do real work. §5 Non-Goals names six genuine exclusions (AI delegate, hyper-reactive editing, rank-based owner gates, unanimity gate, real-time co-authoring, public deliberation) each with rationale, and §2.2 Non-Users reinforces them. §6.2 Out-of-Scope is crisp with v2/v2+ tags and reasons ("term defined now, enforcement later" for Constitution). De-scoping is done openly (Context Curator §4.8 "MVP ships a minimal Curator … richer individual-context modeling is deferred"). Open-items density is appropriate for the stakes: ~10 `[ASSUMPTION]`, 2 open questions, 1 `[NOTE FOR PM]` — and every assumption is indexed in §9 with a clean roundtrip. For a green-light-to-build personal blueprint this density is healthy, not blocking.

### Findings
- *(none material — the Lazy Consensus tension in §1 is the one scope-adjacent gap, already filed there)*

## 6. Downstream usability — strong (one definitional gap)

Glossary is present, rich (24 terms), and the FR/UJ/SM bodies use those terms with discipline. Cross-references resolve: FR-24→FR-26, FR-23→FR-16, FR-31→NFR-4, the Guardrails and Open Questions all point at FRs that exist, and SM "Validates FR-x" ranges are all valid. Sections are standalone-readable via Glossary terms rather than "see above." All three UJs have named protagonists carrying context inline; no floating UJs; every UJ is realized by at least one feature, and every feature names the UJs it realizes. IDs are contiguous and unique (FR-1…FR-31, no gaps, no dupes) with one ordering wrinkle noted below.

The one real downstream risk is definitional, not mechanical (see finding) — story creation and the SM-2 acceptance check both need "ratified" pinned down.

### Findings
- **medium** "Ratified" is load-bearing but undefined and unmapped (Glossary, UJ-1/2/3, SM-2/SM-4/SM-5) — "ratified" appears in all three UJ climaxes and in the *primary* metric SM-2 ("takes ≥1 Artifact from import → ratified"), yet it is not a Glossary entry and is never mapped to the state vocabulary the FRs actually use (`agreed`, `applied`, the partial-convergence model in FR-17). Because convergence is explicitly *partial* (§4.6 — agreed work advances without unanimity), it is genuinely unclear what "ratified" means: a section reaching `agreed`+applied, or the whole Artifact reaching some terminal state. This directly blocks a clean acceptance test for SM-2 and will force downstream guessing. *Fix:* add "Ratified" to the Glossary, defined against existing states (e.g., "an Artifact/section is *Ratified* when all in-scope Change Proposals have reached `agreed` and applied, with no open Carry-Over") and use it consistently.

## 7. Shape fit — strong

The shape matches the product. IdeaPot is a multi-stakeholder team-collaboration product where the experience *is* the product, so UJs with named protagonists are load-bearing — and they are present and doing work, not ceremony. The doc is neither over-formalized (no UJ-density bloat for a single operator — this genuinely has multiple distinct roles) nor under-formalized (it's not a bare capability spec for a UX-heavy product). The medium-rigor "personal build blueprint" self-framing in §0 is honored: assumptions are tagged, deep "how" is correctly pushed to the addendum/architecture rather than smuggled into the PRD. Platform (hybrid web + Local Daemon) and the chain-top role are both stated, which is what justifies the traceability investment.

### Findings
- *(none material)*

## Mechanical notes

- **FR-31 out of numeric order.** FR-31 (§4.7, "Preserve and export the provenance dag") is correctly placed semantically in the Provenance DAG section but breaks contiguity — a reader following numbers goes FR-22 → FR-31 → FR-23. It was clearly appended to resolve OQ-6. IDs remain unique and all 31 are present, so this is cosmetic, but §0 promises "globally-numbered FRs nested beneath" features and this is the one violation. *Fix (optional):* renumber to FR-23 and shift the rest, or leave it and accept the seam.
- **Glossary shorthand: "Round" / "Batch."** "Convergence Round" is frequently shortened to "Round" (e.g., "next Round," "per Round," "reset each Round"). "Batch" is used as a near-synonym ("batch synthesis," "in batches," "next batch"). The Glossary blesses "Batch" as an alias ("Also 'Batch.'") so that's defensible; "Round" as a bare shorthand is mild drift. Low impact, but strict verbatim discipline would either add "Round (shorthand)" to the Glossary entry or expand the term.
- **Comment-state vocabulary overload.** Comment lifecycle terms — `clarifying`, "clarified", `agreed`-eligible — are quoted in FR-4/FR-7 but not in the Glossary, and `agreed`-eligible (a *clarified-comment* state) reads dangerously close to the proposal-level `agreed` consensus state (FR-16/FR-17). Story authors could conflate them. *Fix:* add the comment states to the Glossary, or rename "`agreed`-eligible" to "`round-eligible`" / "clarified" to avoid collision with consensus `agreed`.
- **"Session" / "Convergence Session" not in Glossary.** Used throughout ("convergence session," "per-session," Member def) but undefined as a term while "Session Config" is defined. Low; add "Session" for completeness.
- **Assumptions Index roundtrip — clean.** All ~10 inline `[ASSUMPTION]` tags appear in §9, with two intentional consolidations (SM-1/SM-3 combined; Integration line + Platform line merged into "Integration/Platform"). No orphan index entries, no un-indexed inline tags. Good.
- **Session Config — consistent.** Defaults (75% / 2h / 5-per-Round) match across Glossary, FR-15/16/17/18, and §6.1. No drift.
- **Cross-references — all resolve.** Spot-checked FR-24→FR-26, FR-23→FR-16, FR-31→NFR-4, NFR-2/3 → FRs, Guardrails → FRs, Open Questions → FRs, SM "Validates" ranges. No dangling references found.
- **MVP scope coverage — complete.** §6.1 In-Scope enumerates every FR (FR-1…FR-31) plus Session Config; nothing in scope is unlisted and nothing listed is undefined.
