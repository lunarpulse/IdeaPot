---
workflowStatus: 'completed'
totalSteps: 5
stepsCompleted: ['step-01-detect-mode', 'step-02-load-context', 'step-03-risk-and-testability', 'step-04-coverage-plan', 'step-05-generate-output']
lastStep: 'step-05-generate-output'
nextStep: ''
lastSaved: '2026-06-22'
workflowType: 'testarch-test-design'
inputDocuments:
  - _bmad-output/planning-artifacts/prds/prd-IdeaPot-2026-06-20/prd.md
  - _bmad-output/planning-artifacts/architecture.md
  - _bmad-output/planning-artifacts/epics.md
---

# Test Design for Architecture: IdeaPot (System-Level)

**Purpose:** Architectural concerns, testability gaps, and NFR requirements for the Architecture/Dev teams. A contract between QA and Engineering on what must be decided or built before test development can start. Companion recipe lives in `test-design-qa.md`.

**Date:** 2026-06-22 · **Author:** Murat (Master Test Architect) · **Status:** Architecture Review Pending
**Project:** IdeaPot · **PRD:** `planning-artifacts/prds/prd-IdeaPot-2026-06-20/prd.md` · **ADR:** `planning-artifacts/architecture.md` (D1–D48, P0–P8)

---

## Executive Summary

**Scope:** Whole-product test architecture for IdeaPot — a team-convergence engine for AI-generated artifacts — spanning 11 epics / 57 stories, FR-1…FR-46, NFR-1…NFR-7.

**Business context (from PRD):** *Trust is the scarce resource* (when uncertain, the system stays silent) and *power is neutralized by structure, not policy*. The product's value is an **immutable, tamper-evident decision record** the team can trust.

**Architecture (from D1–D48):** full-stack Rust (Leptos+Axum+Postgres 18); append-only fact ledger + pure `decide`/`evolve` deterministic fold; constitution-as-data interpreter; hexagonal ports & adapters; tamper-evidence via hash-chain + signed checkpoints + Rekor anchoring; thin-worker daemon behind an OS sandbox. The load-bearing tension is **trustworthy non-deterministic AI output under an immutable-audit mandate.**

**Expected scale (NFR-7):** ~50 concurrent active editors / 100 read-only observers per session; ~500 live connections per server; comment/vote propagation P95 ≤ 500 ms.

**Risk summary:** **22 risks** — **1 P0 (score 9)**, **13 P1 (score 6)**, 6 P2, 2 P3. **14 high-priority (≥6) require mitigation.** Estimated test effort **~220–375 h distributed across the E1→E11 build** (≈ 5.5–9.5 weeks for 1 engineer / ≈ 3–5 weeks for 2), with the determinism + conformance harness front-loaded (≈ 2–3 weeks). The architecture is exceptionally test-aware (it already names a D29 chaos/contract battery + D32 anti-vacuous conformance); the work is to make those gates **real, non-vacuous, and correctly ordered**, and to close the decision gaps below.

---

## Quick Guide

### 🚨 BLOCKERS — Team Must Decide (can't write the dependent tests without these)

> **✅ RESOLVED 2026-06-22 via party-mode roundtable** (per spec + long-term correctness; full record in
> `planning-artifacts/test-design-decisions-2026-06-22.md`, back-propagated to `architecture.md` D49–D55):
> **B1 → D49** (P95 ≤ 200 ms inspection + mandatory `as-of` STALE watermark) ·
> **B2 → D50** (deterministic bidirectional egress `RedactionPort` + ciphertext-per-key crypto-shred; closes D30) ·
> **B3 → D51** (machine floor = verifiability-not-veracity; necessary-not-sufficient) ·
> **B4 → D52** (`ReasonedObjection`/`ObjectionResolved` lineage; dissent preserved-when-overruled) ·
> **B5 → D53** (per-dependency health state-enum oracle; UX owns copy).
> The three TBD seams also closed: cost-ceiling vs clock-freeze → **D54** (distinct events); region-maturity revert → **D43** (fold-only `RegionReopened`, no upcaster); delivery-fault port → **D55** (shared FSM, only `Confirmed` is consent). Original framing retained below for provenance.

1. **B1: NFR-3 has no latency SLA** — "convergence state inspectable at any time" is unquantified, so NFR-3 cannot be gated. Pin a P95 (recommend ≤ 500 ms, aligned with NFR-7). *(Owner: Architect/PM — before E3.)*
2. **B2: Utterance-egress redaction seam is missing** — D14/D18 redact secrets on *ingress* only; D30 records an open item where a model could *parrot a secret into the immutable ledger*. Define an egress-redaction seam + policy. *(Owner: Architecture/Security — before E5.)*
3. **B3: Grounding-sufficiency machine bar is loose** — the hard "≥1 ref or not emitted" gate is testable, but the *sufficiency* floor (link resolves? claim text present? match threshold?) is unspecified. Pin the machine-verifiability floor. *(Owner: Architecture — before E6.)*
4. **B4: Reasoned-objection / dissent schema is TBD** — FR-45 requires dissent "preserved even when overruled" and reachable in archaeology (FR-21). Finalize the event field/type. *(Owner: Architecture — before E7.)*
5. **B5: NFR-5 degradation-signal oracles unpinned** — "degrade visibly" is only testable if each per-dependency signal (banner text / state enum) is a fixed contract. Pin the oracles. *(Owner: Architecture/UX — before E3/E5.)*

**What we need:** decide these 5 items pre-implementation, or the corresponding NFR-3, secret-egress, grounding, dissent, and degradation tests are blocked.

### ⚠️ HIGH PRIORITY — Team Should Validate (we recommend, you approve)

1. **R-01 (Determinism/replay):** golden-master byte-identical replay + mutation-of-the-golden-encoder must exist **from story 1** and gate **every** reducer change. *(Architecture/Core to approve as a merge gate.)*
2. **R-02 + R-14 (Anti-vacuous + build-order):** each port's conformance suite is **mutation-tested**, and the Story-1.1b gate registry enforces build-order (`freeze_before_autonomy` ⇒ E8.2 ≤ E8.1a; `redaction_canary` gate-1). *(Dev/Core to approve.)*
3. **Shared seams to finalize once:** `DeliveryFaultPort`/`NotificationPort` delivery-status FSM (shared E3+E8), region-maturity revert **upcaster** (D43/reopen), and the **cost-ceiling-pause vs clock-freeze** event distinction (D28 vs D36) so replay stays deterministic. *(Architecture to confirm.)*

### 📋 INFO ONLY — Solutions Provided (review, no decision)

1. **Test strategy:** Rust Unit/Domain + Golden/Property + testcontainers Integration + per-port Conformance/Contract + Playwright E2E (web) + k6 perf. Pure logic → Unit; contracts → Integration/Conformance; journeys → E2E only.
2. **Tooling:** `cargo test`/`proptest`/`cargo-mutants`/testcontainers; Playwright (web E2E + axe-core a11y); k6 (NFR-7); `cargo-deny`/`cargo-about` (vendored-license NOTICE).
3. **Tiered CI:** PR (determinism + conformance + fast integration, < 15 min) · Nightly (chaos/fuzz/E2E) · Weekly (k6 perf, capture-resistance sim).
4. **Coverage:** ~10 risk-aligned suites (A–J), ~60+ atomic scenarios, prioritized P0–P3 — see `test-design-qa.md`.
5. **Quality gates & test recipes:** see `test-design-qa.md` (P0 = 100 %, P1 ≥ 95 %, ≥3 adapters per stateful port).

---

## Risk Assessment

**Total: 22 risks** — 14 high-priority (≥6), 6 medium, 2 low. `risk_threshold = p1` ⇒ **P0+P1 (14) are the gating set.** Owners are role/epic-scoped (no named team yet).

### High-Priority Risks (Score ≥6) — IMMEDIATE ATTENTION

| Risk ID | Cat | Description | P | I | Score | Mitigation | Owner | Timeline |
|---|---|---|---|---|---|---|---|---|
| **R-01** | DATA | Reducer/event-schema **version drift** breaks byte-identical replay → silent false-green; invalidates the audit value-prop (NFR-2/4) | 3 | 3 | **9** | Golden-master replay CI + `reducer_version`/upcaster gate + mutate-the-golden-encoder | Determinism/Core | E1, from story 1 |
| **R-02** | TECH | **Vacuous conformance suites** (false-green LSP) — port correctness becomes illusory | 2 | 3 | **6** | Mutation-test each suite (mutant adapter → RED); disqualify un-expressive mocks | QA/Test-Arch | E1 → ongoing |
| **R-03** | SEC | **Secret leakage into the immutable/anchored/exported ledger**; egress/parrot path unmitigated in v1 | 2 | 3 | **6** | Redaction canary gate-1 (0 plaintext) + **author the egress seam (B2)** | Security | E4/E5 |
| **R-04** | SEC | **Access fail-open** — empty/unknown roster passing, or ACL-hidden content leaking | 2 | 3 | **6** | Fail-closed eligibility test; ACL-hidden = absent (no teaser); RLS defense-in-depth | Security | E3/E7 |
| **R-05** | BUS | **Lazy-consensus false auto-approval** (silence→yes) under delivery/timer/dispute race | 2 | 3 | **6** | Differential control (passes WITH delivery+window+quorum, not WITHOUT); freeze suppresses timers | Convergence/Gov | E8 |
| **R-06** | TECH | **Constitution interpreter poison/non-determinism** (folded≠pinned, CAS-miss, non-total) | 2 | 3 | **6** | folded==pinned self-check; fixed-point determinism; admissibility validator + totality fuzz | Governance/Constitution | E2 |
| **R-07** | SEC | **Governance capture-resistance failure** — *bounded: evidence, not proof* | 2 | 3 | **6** | Temporal-firewall, monotonic-ratchet, liveness-after-amendment — mechanism invariants only | Governance | E2/E7/E8 |
| **R-08** | DATA | **SSI conflict mishandled** (blind retry) → lost/duplicated vote/comment intent | 2 | 3 | **6** | testcontainers 40001-visible → re-decide on fresh state (≤3); `(stream_id,command_id)` UNIQUE | Ledger/Data | E1 + write paths |
| **R-09** | DATA | **Presence/ephemeral data leaks into the durable DAG** (NFR-7 zero-leak) | 2 | 3 | **6** | Ephemeral-leak canary + inject-leak mutant (auto-RED); UNLOGGED table physically separate | Real-time | E3 |
| **R-10** | SEC | **Sanitizer/XSS bypass** in the Shared Renderer → stored XSS reaches another member | 2 | 3 | **6** | Planted-payload tests (script/event-handler/mermaid/KaTeX); sanitizer-mutant MUST fail; CSP | Frontend/Security | E1/E5 |
| **R-11** | DATA | **Tamper-evidence weakness** — payload-only preimage, re-hash of upcast form, missing anchoring | 2 | 3 | **6** | Preimage-tamper test (`actor`-only change → new hash); upcast only post-verify; Rekor chaos | Ledger/Security | E1/E10 |
| **R-12** | TECH | **LLM re-invocation on the replay path** imports non-determinism | 2 | 3 | **6** | Replay panic-adapter (model call unrepresentable) + positive control | AI/Model-saga | E5 |
| **R-13** | SEC | **Daemon sandbox / path-escape** → host compromise / exfiltration | 2 | 3 | **6** | Path canonicalize+confine fail-closed; sandbox-escape attempts; allowlist ∩ manifest | Security/Daemon | E4/E5 |
| **R-14** | OPS | **Gate build-order inversion** — a guard lands after the risk it guards | 2 | 3 | **6** | Story-1.1b fail-closed gate registry enforces order in CI | QA/Test-Arch | Continuous |

### Medium-Priority Risks (Score 4)

| Risk ID | Cat | Description | P | I | Score | Mitigation | Owner |
|---|---|---|---|---|---|---|---|
| R-15 | DATA | Last-Event-ID resume gap / NOTIFY-missed / dropped-event >0.1% could drop a comment/vote | 2 | 2 | 4 | gap-free/NOTIFY-recovery/under-loss tests; seq-reconcile backstop *(→P1 if reconcile thin)* | Real-time |
| R-16 | BUS | Weak/insufficient grounding accepted (soft bar undefined) | 2 | 2 | 4 | Verifiability floor cassette + anti-vacuous emit gate; **needs B3** | AI/Model-saga |
| R-17 | PERF | NFR-7 latency/capacity unmet at scale (single-node job-queue caveat) | 2 | 2 | 4 | k6 load/stress/spike/soak post-baseline | Platform |
| R-18 | OPS | NFR-6 accessibility regressions (0-violation gate, keyboard DAG canvas) | 2 | 2 | 4 | axe-core CI + manual keyboard audit of the DAG canvas | Frontend/A11y |
| R-19 | TECH | Golden-vector matrix flake/maintenance (platform × serde × Rust) | 2 | 2 | 4 | "regen only by explicit command"; CI matrix | QA/Test-Arch |
| R-20 | DATA | Region-maturity revert / export upcaster correctness | 2 | 2 | 4 | maturity-as-fold replay; upcaster total+idempotent; export round-trip | Convergence |

### Low-Priority Risks (Score 3)

| Risk ID | Cat | Description | P | I | Score | Action |
|---|---|---|---|---|---|---|
| R-21 | SEC | MCP/skills invocation seam activated without gates | 1 | 3 | 3 | Keep invocation deferred; guard test that the seam stays inert in v1 |
| R-22 | OPS | NFR-3 observability latency SLA undefined → untestable | 3 | 1 | 3 | **Clarification (B1), not a test:** pin P95 for state-projection updates |

#### Risk Category Legend
**TECH** technical/architecture · **SEC** security · **PERF** performance · **DATA** data integrity · **BUS** business impact · **OPS** operations.

---

## NFR Testability Requirements

What the architecture must provide so NFR validation can be automated later (planning guidance, not final evidence).

| NFR Category | Threshold / Requirement | Design Support | Gap / Decision Needed | Planned Evidence |
|---|---|---|---|---|
| Security (NFR-2 tamper-evidence) | Append-only + hash-chain + signed checkpoints + Rekor, CI-gated | **Supported** | — | golden vectors; chain-verify log; anchoring FSM trace |
| Security (secret custody) | Secrets never in ledger | **Partial** | **B2 egress seam** | redaction-canary report (0 plaintext) |
| Performance (NFR-7) | P95≤500 / P99≤1s / vote≤750 / reconnect≤2s; cap 50/100/500; dropped<0.1% | **Supported** | post-baseline only | k6 summary.json; realtime_truth_harness |
| Performance (NFR-1 general) | "soft-real-time" general baseline | **Unknown** | clarify general baseline | subsumed by NFR-7 |
| Reliability (NFR-5) | No silent failure; per-dependency degraded behavior + observable signal | **Supported** | **B5 pin signal oracles** | fault-injection assertions per dependency |
| Observability (NFR-3) | "inspectable at any time" | **Unknown** | **B1 — no latency SLA** | projection-update latency report *(after SLA)* |
| Maintainability/Determinism (NFR-4) | Byte-identical replay, CI-gated; models replayed-not-reinvoked | **Supported** | — | replay-diff report (0 divergence); drop→rebuild |
| Accessibility (NFR-6) | WCAG 2.1 AA; 0 violations on key flows; keyboard-complete DAG | **Supported** | — | axe 0-violations report; keyboard-audit checklist |

**Unknown thresholds → clarification items, not guessed:** NFR-3 latency SLA (B1/R-22), NFR-1 general baseline (R-17). Final PASS/CONCERNS/FAIL belongs to `nfr-assess` after implementation evidence exists.

---

## Testability Concerns and Architectural Gaps

### 🚨 ACTIONABLE CONCERNS — Architecture Team Must Address

#### Blockers to fast feedback (what we need from architecture)

| Concern | Impact on testing | What architecture must provide | Owner | Timeline |
|---|---|---|---|---|
| **NFR-3 latency unspecified** | NFR-3 has no assertable threshold | A pinned P95 SLA (recommend ≤ 500 ms) | Architect/PM | before E3 |
| **No egress-redaction seam** | Cannot inject "model returns a secret" and assert it's caught before append | An egress-redaction seam + policy (D30 open item) | Architecture/Security | before E5 |
| **Grounding floor loose** | No deterministic acceptance for grounding sufficiency | Machine-verifiability floor (resolve + claim-text-present + threshold) | Architecture | before E6 |
| **Dissent schema TBD** | Cannot assert dissent is preserved/reachable | A `Vote`/dissent event field reachable in archaeology | Architecture | before E7 |
| **NFR-5 signal oracles unpinned** | "Degrade visibly" is unfalsifiable | Fixed per-dependency signal contracts (banner/state enum) | Architecture/UX | before E3/E5 |

#### Architectural improvements needed

1. **Provider-failure cassette corpus does not exist.** D32 mandates a third cassette/fault adapter; the recorded 429 / mid-stream-disconnect / truncation / malformed-tool-call / filter transcripts are test data that must be authored, and they gate the E5 ModelPort suite. *Required change:* define the recorded-transcript format + author the corpus. *Owner:* AI/Model-saga + QA. *Timeline:* E5.
2. **Live-LLM lane policy undefined.** *Required change:* state which assertions run against deterministic cassettes vs the gated live lane, and quarantine the live lane (and Rekor network) from the deterministic gate suite. *Owner:* QA/Test-Arch. *Timeline:* E5.

### Testability Assessment Summary (FYI)

#### What works well
- **Controllability:** every dependency is a hexagonal port; `ClockPort`/`RngPort`/`IdPort` make time/randomness injectable; event-sourcing seeds any state by appending events; constitution-as-data seeds policy via `RoundOpened.policy_slice`; first-class real-time fault injection (`DeliveryFaultPort`/`ChangeFeedPort`/`PresencePort`).
- **Observability:** the replay-diff utility returns the first divergence `seq` as a *value* (with a corrupt-a-golden positive control) — deterministic assertions, not log scraping; typed domain errors carry `{seq, field, expected, got}`; the per-stream hash is one fingerprint.
- **Reliability:** the pure core is perfectly reproducible; per-stream hash-chains isolate tests; SKIP-LOCKED + idempotency keys make jobs parallel-safe; disposable projections support drop→rebuild.

#### Accepted trade-offs (no action required)
- **Capture-resistance is "evidence, not proof."** Tests assert mechanism invariants only; real collusion/sybil/social-engineering sits outside the kernel. Acceptable for v1 — state it to prevent a "tests pass ⇒ capture-proof" false-green.
- **NFR-7 numeric targets are post-baseline.** Correctness is decoupled from latency (counter-metrics protect integrity), so perf tuning can follow a functional baseline.
- **Single-node Postgres job queue** is fine at team scale; revisit on scale pressure.

---

## Risk Mitigation Plans (architecture/dev-owned; ≥6)

> QA-owned test recipes (the actual gates) live in `test-design-qa.md`. Below are the **architectural** actions only.

#### R-01 — Determinism/replay drift (9, CRITICAL)
1. Land the canonical codec + golden-vector harness + golden-master replay gate in the scaffold story (before any feature).
2. Wire `reducer_version` + read-time upcasters; a frozen historical-log fixture must replay byte-identical on every reducer change.
3. Make the golden mutation-adequate: a non-canonical mutant encoder must fail CI.
**Owner:** Determinism/Core · **Timeline:** E1 story 1 · **Status:** Planned · **Verification:** drop→rebuild byte-identical + corrupt-a-golden positive control.

#### R-03 / B2 — Secret egress into the ledger (6, HIGH)
1. Define an egress-redaction transform on the model-utterance path (mirror of the D14 ingress redaction), with the salt sourced via `RngPort` and recorded for replay determinism.
2. Specify policy when a suspected secret is detected (block append + flag, never silently freeze).
**Owner:** Architecture/Security · **Timeline:** before E5 · **Status:** Planned · **Verification:** inject a secret-bearing utterance → caught before append; ingress canary stays green.

#### R-04 — Access fail-open (6, HIGH)
1. Confirm eligibility is a pure fold over the `RoundOpened`-pinned ACL snapshot; empty/unknown roster ⇒ nothing passes.
2. Ensure ACL-hidden content is *absent* (no 403 teaser, no existence leak via presence).
**Owner:** Security · **Timeline:** E3 (3.4) / E7 (7.3) · **Status:** Planned · **Verification:** empty-roster fixture passes nothing; hidden content invisible to an unentitled member.

#### R-05 / B4 — Lazy-consensus false-yes + dissent schema (6, HIGH)
1. Finalize the delivery-status FSM (`Queued/Sent/Delivered/Confirmed/Failed`) and the dissent event field (preserved when overruled, reachable in archaeology).
2. Keep lazy-pass gated on confirmed delivery + elapsed window + quorum, suppressed during clock-freeze.
**Owner:** Convergence/Governance · **Timeline:** before E7/E8 · **Status:** Planned · **Verification:** differential control (no pass without confirmed delivery); dissent reachable via FR-21 traversal.

#### R-06 — Constitution interpreter poison (6, HIGH)
1. Keep the interpreter total + bounded (non-Turing-complete), fixed-point, fail-closed on CAS miss.
2. Maintain the `folded_hash == pinned_hash` self-check as a poison-halt.
**Owner:** Governance/Constitution · **Timeline:** E2 · **Status:** Planned · **Verification:** perturb-the-policy → halt; totality fuzz; admissibility-validator mutation.

#### R-11 — Tamper-evidence weakness (6, HIGH)
1. Hash the full header preimage incl. `prev_hash`; compute once over as-written bytes; apply upcasters only to the in-memory projection after verification.
2. Ship signed checkpoints + Rekor anchoring as a separate FSM event (valid offline).
**Owner:** Ledger/Security · **Timeline:** E1 (1.2) / E10 · **Status:** Planned · **Verification:** changing `actor` alone changes the hash; genesis start-refusal on tamper.

#### R-13 — Daemon sandbox / path-escape (6, HIGH)
1. Confine acquisition to canonicalized, read-only mount roots (reject `..`/symlink escape, fail-closed); admit only on the session-allowlist ∩ capability-manifest intersection.
2. Keep the OS sandbox (bwrap/seccomp/Landlock) wrapping every capability execution; no host write path.
**Owner:** Security/Daemon · **Timeline:** E4/E5 · **Status:** Planned · **Verification:** path-escape + sandbox-escape attempt suites; no-write assertion.

> R-02, R-07, R-08, R-09, R-10, R-12, R-14 mitigations are gate-construction (QA/test) — see `test-design-qa.md`; their architectural prerequisites are already satisfied by D29/D32/D45.

---

## Assumptions and Dependencies

#### Assumptions (architectural)
1. The PRD↔architecture reconciliation is complete (readiness report = READY, 2026-06-22); epics were generated against the reconciled PRD.
2. v1 ships the seams (constitution governance layer, MCP invocation, weighted voting) but defers their *behavior*; tests assert the seams stay inert.
3. NFR-7 numeric targets are validated post-functional-baseline; correctness counter-metrics gate integrity independently of latency.
4. Self-hosted and commercial deployments share the same architecture (D27); the installer confers no authority (D33.f).

#### Dependencies
1. **B1 NFR-3 SLA** — required before E3 test design.
2. **B2 egress seam, B3 grounding floor, B4 dissent schema, B5 signal oracles** — required before E5/E6/E7/E3 respectively.
3. **Provider-failure cassette corpus** — required before the E5 ModelPort suite.
4. **Real Postgres (testcontainers)** + **Rekor test-double** — required for SSI/RLS and anchoring tests.

#### Risks to the plan
- **Risk:** decision gaps (B1–B5) slip, blocking dependent NFR/AI/consensus tests. **Impact:** the corresponding gates can't be authored, leaving trust-critical paths unguarded. **Contingency:** sequence B1–B5 ahead of their epics; until resolved, the affected NFRs carry CONCERNS and the features are not merge-eligible.
- **Risk:** schedule pressure inverts gate build-order (R-14). **Impact:** a risk ships before its guard. **Contingency:** the Story-1.1b registry fails CI closed if a guarded feature merges ahead of its gate.

---

**End of Architecture Document.** Next: Architecture team resolves B1–B5 and approves the merge gates; QA proceeds per `test-design-qa.md`.
