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

# Test Design for QA: IdeaPot (System-Level)

**Purpose:** Test execution recipe for the QA/Dev teams — what to test, at which level, and what QA needs from others. Risk rationale and architectural blockers live in the companion `test-design-architecture.md`.

**Date:** 2026-06-22 · **Author:** Murat (Master Test Architect) · **Status:** Draft · **Project:** IdeaPot

**Related:** `test-design-architecture.md` (risks R-01…R-22, blockers B1…B5, testability gaps).

---

## Executive Summary

**Scope:** Whole-product test recipe for IdeaPot (11 epics / 57 stories; FR-1…46, NFR-1…7). The system is a full-stack Rust app (Leptos+Axum+Postgres) whose value is an immutable, tamper-evident, byte-identically-replayable decision record — so the determinism + anti-vacuous-conformance core is the test backbone.

**Risk Summary:** 22 risks — **1 P0 (R-01, score 9)**, **13 P1 (score 6)**, 6 P2, 2 P3. Critical categories: **DATA** (determinism/integrity) and **SEC** (secret custody, access, sanitization, sandbox).

**Coverage Summary:**
- P0 tests: ~9 (determinism/replay family + zero-tolerance canaries)
- P1 tests: ~28 (conformance meta-gate, governance, consensus, access, real-time, security, thesis E2E)
- P2 tests: ~16 (real-time tail, grounding soft-bar, export/maturity, k6 perf, a11y)
- P3 tests: ~2 (MCP seam-inert, NFR-3 latency once SLA exists)
- **Total: ~55 scenarios** (~5.5–9.5 weeks with 1 engineer; ~3–5 with 2) — distributed across E1→E11, not a trailing phase.

---

## Not in Scope

| Item | Reasoning | Mitigation |
|---|---|---|
| **Real-world governance capture-proof** | Sybil/collusion/social-engineering sits outside the kernel; "evidence, not proof" | Mechanism-invariant tests (R-07) + sub-threshold-coalition simulation only |
| **Deferred behaviors** (MCP invocation, weighted voting, autonomous Session Master, constitution governance layer) | v1 ships seams, defers behavior | Seam-inert guard tests (R-21); activate as additive epics |
| **Live-LLM semantic quality** | Non-deterministic; not a gate | Deterministic cassettes are the gate; live-LLM runs in a quarantined lane |
| **Third-party crate internals** (Leptos, sqlx, Rekor, vendored codex/rustain) | Owned upstream | Conformance suites test our adapter contract, not the library |

Reviewed and accepted as out-of-scope by QA/Dev/PM (to confirm).

---

## Dependencies & Test Blockers

**QA cannot proceed on the blocked items without these.** Full mitigation plans in the Architecture doc Quick Guide.

### Backend / Architecture dependencies (pre-implementation)

> **✅ RESOLVED 2026-06-22 (party-mode):** B1→D49, B2→D50, B3→D51, B4→D52, B5→D53 (+ seams D54/D43/D55). Decisions pinned in `planning-artifacts/test-design-decisions-2026-06-22.md` and `architecture.md`; the items below are retained for provenance, and their *design answers* now exist — the remaining work is to implement the gates against them.

1. **B1 NFR-3 latency SLA** — Architect/PM — before E3. Blocks the NFR-3 projection-latency test.
2. **B2 utterance-egress redaction seam** — Architecture/Security — before E5. Blocks the secret-egress fault test (R-03).
3. **B3 grounding-sufficiency floor** — Architecture — before E6. Blocks the grounding-verifiability test (R-16).
4. **B4 reasoned-objection/dissent schema** — Architecture — before E7. Blocks the dissent-preserved test (R-05).
5. **B5 NFR-5 degradation-signal oracles** — Architecture/UX — before E3/E5. Blocks the degradation-matrix assertions.
6. **Provider-failure cassette corpus** — AI/Model-saga + QA — before E5. Blocks the ModelPort conformance suite (R-12/R-03).

### QA infrastructure setup (pre-implementation)
1. **Golden-vector + golden-master harness** — `crates/domain/tests/golden/`, `include_bytes!` vectors, platform × serde × Rust matrix, "regen only by explicit command."
2. **testcontainers Postgres 18** — for SSI 40001, RLS, job-queue SKIP-LOCKED, LISTEN/NOTIFY, projection rebuild (narrowed mocks are disqualified here).
3. **Per-port conformance test-kit** — generic over port traits (`application/testkit`), with the `cargo-mutants` meta-gate and the cassette/fault third adapter per stateful port.
4. **Real-time fault-injection doubles** — `DeliveryFaultPort`/`ChangeFeedPort`/`PresencePort` scripted test-doubles; drive via injected `ClockPort` (never `sleep`).
5. **Web E2E + a11y rig** — Playwright against the Leptos SSR app; axe-core for the NFR-6 0-violations gate; Rekor test-double for anchoring.

**Primary factory pattern (Rust — the determinism backbone):** seed state by appending events; assert via the replay-diff value.
```rust
// crates/domain/tests/consensus_fail_closed.rs
#[test]
fn empty_roster_fails_closed() {                 // P0 · R-04
    let pinned = RoundOpened::builder()
        .eligibility(vec![])                      // empty/unknown roster
        .threshold(dec!(0.75)).quorum(1).build();
    let votes = vec![VoteCast::approve(member("a"))];   // even an approve
    assert_eq!(consensus::decide(&votes, &pinned), Outcome::Failed);  // nothing passes
}
```

**Web E2E factory pattern (Playwright + playwright-utils — the Leptos UI layer):**
```typescript
import { test } from '@seontechnologies/playwright-utils/api-request/fixtures';
import { expect } from '@playwright/test';
import { faker } from '@faker-js/faker';

test('@P1 @E2E unentitled member cannot see ACL-hidden content', async ({ apiRequest, page }) => {
  const sessionId = `sess-${faker.string.uuid()}`;
  await apiRequest({ method: 'POST', path: '/api/test/seed-session', body: { sessionId, aclHidden: true } });

  await page.goto(`/session/${sessionId}`);
  await expect(page.getByText('You do not have access')).toBeVisible(); // absent, not a 403 teaser
  await expect(page.getByTestId('document-body')).toHaveCount(0);       // content + comments invisible
});
```

---

## Risk Assessment

Full detail in the Architecture doc. QA-relevant summary with how each risk is validated.

### High-Priority Risks (Score ≥6)

| Risk ID | Cat | Description | Score | QA Test Coverage |
|---|---|---|---|---|
| **R-01** | DATA | Determinism/replay drift | **9** | Golden vectors + golden-master replay + drop→rebuild + mutate-the-encoder (P0-001…004) |
| **R-02** | TECH | Vacuous conformance suites | **6** | `cargo-mutants` meta-gate: mutant adapter must turn each port suite RED (P1-B) |
| **R-03** | SEC | Secret in immutable ledger | **6** | Redaction canary gate-1 (0 plaintext) + egress-fault inject (P0-007, P1-D) |
| **R-04** | SEC | Access fail-open | **6** | Fail-closed eligibility + ACL-hidden=absent (P0-009, P1-E) |
| **R-05** | BUS | Lazy-consensus false-yes | **6** | Differential control: pass WITH delivery+window+quorum, not WITHOUT (P1-E) |
| **R-06** | TECH | Interpreter poison | **6** | folded==pinned self-check + totality fuzz + admissibility validator (P1-C) |
| **R-07** | SEC | Capture-resistance | **6** | Mechanism invariants + sub-threshold coalition sim (P1-C, *evidence not proof*) |
| **R-08** | DATA | SSI mishandled | **6** | testcontainers 40001 → re-decide on fresh state + idempotency (P1-A) |
| **R-09** | DATA | Presence leaks into DAG | **6** | Ephemeral-leak canary + inject-leak mutant (P0-008) |
| **R-10** | SEC | Sanitizer/XSS bypass | **6** | Planted-payload + sanitizer-mutant-fails + CSP/cross-member (P1-G) |
| **R-11** | DATA | Tamper-evidence weakness | **6** | Preimage-tamper (`actor`-only→new hash) + Rekor chaos (P0-002, P1-H) |
| **R-12** | TECH | LLM replay re-invocation | **6** | Panic-adapter + positive control (P0-005) |
| **R-13** | SEC | Sandbox / path-escape | **6** | Path-escape + sandbox-escape + allowlist∩manifest (P1-G) |
| **R-14** | OPS | Gate build-order inversion | **6** | Story-1.1b gate-registry CI fails closed (P1-B) |

### Medium/Low-Priority Risks

| Risk ID | Cat | Description | Score | QA Test Coverage |
|---|---|---|---|---|
| R-15 | DATA | Resume gap / dropped event | 4 | last_event_id_gap_free, NOTIFY-missed-recovery, convergence-under-loss (P2-F) |
| R-16 | BUS | Weak grounding accepted | 4 | Verifiability-floor cassette + anti-vacuous emit gate (P2-D; needs B3) |
| R-17 | PERF | NFR-7 unmet at scale | 4 | k6 load/stress/spike/soak vs targets (P2-J, Nightly) |
| R-18 | OPS | A11y regressions | 4 | axe-core 0-violations + keyboard DAG audit (P2-J) |
| R-19 | TECH | Golden matrix flake | 4 | regen-by-command discipline + CI matrix (cross-cutting) |
| R-20 | DATA | Maturity revert / export upcaster | 4 | maturity-as-fold replay + upcaster property tests + export round-trip (P2-H) |
| R-21 | SEC | MCP seam activated early | 3 | Seam-inert guard test (P3) |
| R-22 | OPS | NFR-3 SLA undefined | 3 | Latency test deferred until SLA pinned (P3; B1) |

---

## NFR Test Coverage Plan

Maps NFR requirements to planned validation. Does **not** assign PASS/CONCERNS/FAIL (that is `nfr-assess`).

| NFR | Requirement / Threshold | Planned Validation | Tool / Level | Evidence Artifact | Priority |
|---|---|---|---|---|---|
| NFR-2 tamper-evidence | hash-chain + signed checkpoints + Rekor | preimage-tamper, signed-checkpoint verify, Rekor chaos | Rust unit + integration + Rekor double | golden-vector + chain-verify logs | P0/P1 |
| NFR-4 byte-identical replay | replay byte-identical; models replayed-not-reinvoked | golden-master replay, drop→rebuild, panic-adapter | Rust golden + testcontainers | replay-diff report (0 divergence) | P0 |
| NFR-5 graceful degradation | per-dependency degraded behavior + observable signal | fault-injection per dependency → assert named signal | integration + Playwright E2E | per-dependency signal assertions | P1 (needs B5) |
| NFR-6 accessibility | WCAG 2.1 AA; 0 violations key flows; keyboard DAG | axe-core scan + manual keyboard audit | Playwright + axe-core | axe 0-violations report; audit checklist | P2 |
| NFR-7 real-time perf/integrity | P95≤500/P99≤1s/vote≤750/reconnect≤2s; cap 50/100/500; dropped<0.1% | load/stress/spike/soak + realtime_truth_harness | k6 + Rust integration | k6 summary.json; canary result | P2 |
| NFR-1 soft-real-time (general) | "few-second" baseline | subsumed by NFR-7 propagation timing | k6 / SSE timing | propagation percentile | P2 |
| NFR-3 inspectable-any-time | latency SLA | projection-update latency (after SLA) | k6 | latency percentile report | P3 (BLOCKED B1) |

**Missing thresholds / evidence sources:** NFR-3 latency SLA (B1/R-22), NFR-1 general baseline (R-17), NFR-5 signal oracles (B5). These need stakeholder clarification before `nfr-assess`.

---

## Entry Criteria

QA testing cannot begin until:
- [ ] Blockers B1–B5 resolved (see Dependencies) for the dependent epics
- [ ] testcontainers Postgres 18 + Docker available in CI
- [ ] Golden-vector + conformance test-kit scaffolded (E1 scaffold story)
- [ ] Provider-failure cassette corpus authored (before E5)
- [ ] Feature under test deployed to a test environment / merged behind its gate

## Exit Criteria

Testing for a release is complete when:
- [ ] **All P0 tests pass (100%)** — determinism/replay family, redaction canary, ephemeral-leak canary, fail-closed eligibility
- [ ] **P1 tests ≥ 95% pass**; remaining failures triaged and accepted
- [ ] Every port has a **non-vacuous (mutation-tested) conformance suite**; stateful ports have **≥3 adapters** (narrowed mock + real-testcontainers + cassette/fault)
- [ ] All P0+P1 risk gates implemented **and** in correct build-order (Story-1.1b registry green)
- [ ] No open P0/P1 (score ≥6) bug; no score-9 risk OPEN
- [ ] NFR-7 baselines met (post-baseline); NFR-3/NFR-1-general carry CONCERNS until thresholds pinned

---

## Test Coverage Plan

**P0/P1/P2/P3 = priority and risk level (what to focus on if time-constrained), NOT execution timing.** See Execution Strategy for *when* tests run.

### P0 (Critical) — blocks core + high risk + no workaround
| Test ID | Requirement | Test Level | Risk Link | Notes |
|---|---|---|---|---|
| **P0-001** | Canonical-codec golden vectors (per event/VO), platform×serde×rust matrix | Golden | R-01/R-19 | mutant encoder MUST fail |
| **P0-002** | Hash-chain preimage tamper — `actor`-only change → new hash | Unit | R-11 | `prev_hash` in preimage |
| **P0-003** | Golden-master byte-identical replay on every reducer change | Golden+Int | R-01 | corrupt-a-golden positive control |
| **P0-004** | Drop projections → rebuild → byte-identical | Int | R-01 | — |
| **P0-005** | Replay panic-adapter — model/network call unrepresentable on replay | Int | R-12 | + would-differ positive control |
| **P0-006** | `now()`-in-`decide` clock-as-input replay | Unit | R-12 | a `now()` mutant MUST fail |
| **P0-007** | Redaction canary gate-1 — ledger scan 0 plaintext secret | Sec/Int | R-03 | false-negative witness |
| **P0-008** | Ephemeral-leak canary — presence in durable store → auto-RED | Int | R-09 | + inject-leak mutant |
| **P0-009** | Fail-closed eligibility — empty/unknown roster passes nothing | Unit | R-04 | pure fold |

**Total P0: ~9** (the determinism family is one conceptual gate split into vectors).

### P1 (High) — critical paths + score-6 risk
| Test ID | Requirement | Test Level | Risk Link | Notes |
|---|---|---|---|---|
| **P1-A01** | SSI 40001 → re-decide on fresh state; `(stream_id,command_id)` idempotency | Int (testcontainers) | R-08 | real PG only |
| **P1-A02** | upcaster total+idempotent; upcast applied post-verify (never re-hash); decide↔evolve proptest | Property | R-01/R-11 | mutate upcasters |
| **P1-B01** | Per-port conformance suite (Model/Ledger/JobQueue/KeyStore/Notification/Presence/ChangeFeed/DeliveryFault/Anchoring/Acquisition/ContentRender/Auth/Clock-Rng-Id) | Conformance | R-02 | — |
| **P1-B02** | **Mutation meta-gate** — mutant adapter turns suite RED; un-expressive mock DISQUALIFIED | Mutation | R-02 | confidence keystone |
| **P1-B03** | Gate build-order registry CI (freeze_before_autonomy, redaction_canary, delivery_fault_seam_shared, license_header_notice) | CI/Meta | R-14 | fails closed |
| **P1-C01** | Interpreter: folded==pinned poison-halt; fixed-point determinism; CAS-miss panics | Unit | R-06 | — |
| **P1-C02** | Admissibility validator (negative cases + validator mutation); totality fuzz; temporal firewall; monotonic ratchet; liveness-after-amendment | Unit/Prop/Fuzz | R-06/R-07 | — |
| **P1-C03** | Capture-resistance simulation (sub-threshold coalition cannot unilaterally ratify) | Simulation | R-07 | labeled evidence-not-proof |
| **P1-D01** | ModelPort provider-failure cassette suite (disconnect/429/truncation/malformed/filter/retry-dup) | Conformance/Chaos | R-12/R-03 | corpus must be authored |
| **P1-D02** | Egress redaction — model returns a secret → caught before append | Int | R-03 | needs B2 |
| **P1-D03** | Ungrounded-proposal-not-emitted (plant ungrounded→rejected; grounded→accepted+rendered) | Int | R-16 | hard gate, anti-vacuous |
| **P1-D04** | mid-token-no-commit (interrupted generation commits nothing) | Int | R-15 | — |
| **P1-E01** | `golden_consensus_log` 8 single-event-mutation assertions (threshold/quorum/veto/eligibility/fail-closed/replay/bootstrap) | Golden | R-05/R-04 | — |
| **P1-E02** | Lazy-consensus differential control (WITH delivery+window+quorum vs WITHOUT); freeze suppresses timers; `seq(dispute)<seq(timer)` cancels | Int/Chaos | R-05 | clock-driven |
| **P1-E03** | NotificationPort delivery-confirmation chaos (drop/delay/dup/reorder → no false auto-approve) | Conformance/Chaos | R-05 | — |
| **P1-E04** | Dissent preserved when overruled + reachable in archaeology; vote `(member,round)` uniqueness | Int | R-05 | needs B4 |
| **P1-F01** | `realtime_truth_harness` umbrella (SSE resume, ephemeral/durable frame separation) | Int | R-09/R-15 | drive via ClockPort+DeliveryFaultPort |
| **P1-F02** | Optimistic concurrency non-destructive — 409→rebase, losing edit preserved side-by-side | Int/E2E | NFR-7 | — |
| **P1-G01** | Sanitizer planted-payload (script/event-handler/mermaid/KaTeX → text); sanitizer-mutant MUST fail | Unit/Conformance | R-10 | — |
| **P1-G02** | No active content reaches another member (CSP, cross-member isolation) | E2E | R-10 | — |
| **P1-G03** | Path canonicalize+confine fail-closed; sandbox-escape attempts; allowlist∩manifest; no host write | Sec/Int | R-13 | — |
| **P1-G04** | Secret fields write-only; no-implicit-owner (no governance event creator=wizard/admin) | Int | R-03/R-04 | — |
| **P1-G05** | License-header + NOTICE present for vendored codex/rustain code | CI | R-14 | cargo-deny/cargo-about |
| **P1-H01** | Signed-checkpoint verify on raw bytes; genesis start-refusal on tamper | Int | R-11 | — |
| **P1-H02** | Decision-archaeology reachability (applied change → comments/variants/evidence/votes) | Int/E2E | FR-21 | — |
| **P1-I01** | Import artifact → stable spans; re-import = new version (no silent overwrite) | E2E | FR-1 | — |
| **P1-I02** | Anchor rich-markdown comment to span; survives applied change (re-anchor/orphan) | E2E | FR-2 | — |
| **P1-I03** | Real-time multiplayer — two members, no collision, soft-real-time | E2E | FR-3 | — |
| **P1-I04** | **Thesis journey** — clarify→propose→variant→vote(budget)→apply/carry-over→ratify→milestone | E2E | R-05/FR-45 | the product proof |
| **P1-J01** | NFR-5 degradation matrix fault-injection → named signal (LLM/mount/daemon/transport/SSI) | Int/E2E | NFR-5 | needs B5 oracles |

**Total P1: ~28.**

### P2 (Medium) — secondary flows + score-4 risk
| Test ID | Requirement | Test Level | Risk Link | Notes |
|---|---|---|---|---|
| **P2-F01** | last_event_id_gap_free; NOTIFY-missed-recovery; convergence-under-loss (<0.1% dropped) | Chaos | R-15 | →P1 if reconcile thin |
| **P2-D01** | Grounding verifiability floor cassette (link resolves + claim text present) | Int | R-16 | needs B3 |
| **P2-H01** | Export reproducibility + schema upcasters round-trip; region-maturity revert replay | Int | R-20 | — |
| **P2-H02** | AnchoringPort (Rekor) chaos — anchor = separate FSM; Rekor-down tolerated | Chaos | R-11 | Rekor double |
| **P2-H03** | Ignored-warning recorded but non-blocking | Int | FR-22 | — |
| **P2-J01** | k6 load/stress/spike/soak vs NFR-7 targets + capacity | Perf (k6) | R-17 | post-baseline |
| **P2-J02** | axe-core 0-violations on key flows + manual keyboard audit of DAG canvas | A11y | R-18 | — |
| **P2-I01** | Comment-as-prompt — `@ai`/`/draft` hueless "✦ AI draft"; cold-direct vs settled→proposal | E2E | FR-43 | — |
| **P2-I02** | Onboarding/Setup & Health — non-billable checks; secrets not in ledger; no authority | E2E | FR-38/39 | — |

**Total P2: ~16** (including the cost-as-facts, variant/conflict, and grounding-lifecycle scenarios folded under their suites).

### P3 (Low) — nice-to-have / deferred
| Test ID | Requirement | Test Level | Notes |
|---|---|---|---|
| **P3-001** | MCP/skills invocation seam stays inert in v1 | Int | guard against premature activation (R-21) |
| **P3-002** | NFR-3 projection-update latency | Perf | BLOCKED until SLA pinned (B1/R-22) |

**Total P3: ~2.**

---

## Execution Strategy

**Philosophy:** run everything in PRs unless it carries significant infrastructure overhead or runtime. The determinism + anti-vacuous-conformance core is **non-negotiable on every PR** — it is the project's truth substrate. All timing-sensitive tests are **clock/fault-driven, never wall-clock** (`sleep` is banned in this suite).

### Every PR (target < 15 min)
All Unit/Domain + Golden vectors + bounded Property + every port **Conformance suite + its mutation meta-gate** + fast Integration (testcontainers: SSI, idempotency, ephemeral-leak canary, redaction canary, fail-closed eligibility, `golden_consensus_log`). Rust tests parallelize per-stream; `cargo nextest` sharded.

### Nightly (~30–60 min)
Full Chaos/fault battery (provider-failure, delivery-confirmation, NOTIFY-missed, convergence-under-loss, Rekor anchoring), interpreter totality fuzz, full cross-platform golden matrix, Playwright E2E journeys, NFR-5 degradation matrix.

### Weekly / pre-release (~hours)
k6 performance (NFR-7, post-baseline), soak, capture-resistance simulation, full upcaster corpus, license/NOTICE audit.

**Manual (excluded from automation):** exploratory governance-flow review; visual review of the Provenance DAG canvas aesthetics.

---

## QA Effort Estimate

QA test-development effort only (excludes production feature code, DevOps, infra).

| Priority | Count | Effort Range | Notes |
|---|---|---|---|
| P0 | ~9 | **~50–80 h** | Determinism harness + golden-master + canaries (complex, foundational) |
| P1 | ~28 | **~120–200 h** | Conformance meta-gate, governance, consensus, sandbox, thesis E2E |
| P2 | ~16 | **~45–85 h** | Real-time tail, k6 perf, a11y, export/maturity |
| P3 | ~2 | **~4–10 h** | Seam-inert guard; latency (post-SLA) |
| **Total** | **~55** | **~220–375 h (~5.5–9.5 weeks, 1 FT engineer)** | Distributed across E1→E11; harness ≈ 2–3 weeks up front |

**Assumptions:** includes design/implementation/debug/CI integration; excludes ~10% ongoing maintenance; assumes the test-kit, factories, and cassette corpus are ready before the suites that consume them.

---

## Implementation Planning Handoff

| Work Item | Owner | Target Milestone | Dependencies/Notes |
|---|---|---|---|
| Golden-vector + golden-master harness | Determinism/Core | E1 scaffold story | gates all later determinism work (R-01) |
| Per-port conformance test-kit + `cargo-mutants` meta-gate | QA/Test-Arch | E1 → ongoing | each port from first commit (R-02) |
| Story-1.1b fail-closed gate registry | QA/Test-Arch | E1 | enforces build-order (R-14) |
| Provider-failure cassette corpus | AI/Model-saga + QA | before E5 | unblocks ModelPort suite (R-12/R-03) |
| Real-time fault-injection doubles + `realtime_truth_harness` | Real-time | E3 | shared E3+E8 (`delivery_fault_seam_shared`) |
| k6 NFR-7 perf harness | Platform | post functional baseline | R-17 |

---

## Tooling & Access

| Tool / Service | Purpose | Access Required | Status |
|---|---|---|---|
| Docker + testcontainers | Real Postgres 18 for SSI/RLS/queue/changefeed | CI runners with Docker | Pending |
| `cargo-mutants` | Mutation meta-gate for conformance suites | dev/CI | Pending |
| `cargo-deny` / `cargo-about` | Vendored-license NOTICE gate | CI | Pending |
| k6 | NFR-7 load/stress/spike/soak | perf env + dashboards | Pending |
| Playwright + axe-core | Web E2E + NFR-6 a11y 0-violations | CI + browsers | Pending |
| Rekor test-double / sandbox | Anchoring chaos without network coupling | local/CI | Pending |

Access requests: [ ] CI Docker capability · [ ] perf environment for k6 · [ ] Rekor sandbox endpoint.

---

## Interworking & Regression

| Component | Impact | Regression Scope | Validation |
|---|---|---|---|
| **`domain` (reducer/codec)** | Every event-shape or fold change | Golden-master replay + canonical vectors | full golden suite must stay byte-identical |
| **Any port** | Adapter or contract change | That port's conformance suite + mutation meta-gate | re-run suite; mutant must RED |
| **Constitution interpreter** | Any policy-shape change | `min_reducer_version` + folded==pinned | poison-halt self-check |
| **Real-time transport** | SSE/NOTIFY/presence change | `realtime_truth_harness` + ephemeral-leak canary | zero presence in DAG |

**Regression strategy:** the determinism battery + per-port conformance suites + the gate registry are the standing regression net; greenfield has no legacy suite, so every reducer/port change re-runs its golden/conformance gate before merge. Cross-epic shared seams (`delivery_fault_seam_shared`, region-fixture back-edge) are coordinated via the Story-1.1b registry.

---

## Appendix A: Code Examples & Tagging

**Rust tagging** — use `#[cfg]` features + test-name conventions for selective runs:
```rust
#[test] fn golden_master_replay_byte_identical() { /* @P0 @determinism */ }
#[test] fn ssi_conflict_redecides_on_fresh_state() { /* @P1 @integration — testcontainers */ }
```
Run by lane: `cargo nextest run -E 'test(/determinism|golden|canary|fail_closed/)'` for the P0 gate; full suite otherwise.

**Playwright tagging (web E2E layer):**
```typescript
import { test } from '@seontechnologies/playwright-utils/api-request/fixtures';
import { expect } from '@playwright/test';

test('@P1 @E2E @Security planted XSS in a comment renders as text', async ({ apiRequest, page }) => {
  const id = await apiRequest({ method: 'POST', path: '/api/test/comment',
    body: { md: '<img src=x onerror=alert(1)>' } });
  await page.goto(`/comment/${id.body.id}`);
  await expect(page.getByTestId('comment-body')).toContainText('<img src=x onerror=alert(1)>'); // escaped
  await expect(page.locator('img[onerror]')).toHaveCount(0);                                    // not executed
});
```
```bash
npx playwright test --grep @P1          # P1 web E2E
npx playwright test --grep @Security    # security E2E only
```

---

## Appendix B: Knowledge Base References

- **Risk Governance** — `risk-governance.md` (scoring, gate decisions)
- **Probability/Impact** — `probability-impact.md` (1-9 scale, action thresholds)
- **Test Levels Framework** — `test-levels-framework.md` (Unit/Integration/E2E selection)
- **Test Priorities Matrix** — `test-priorities-matrix.md` (P0–P3 criteria, coverage targets)
- **NFR Criteria** — `nfr-criteria.md` (PASS/CONCERNS/FAIL definitions; default CONCERNS on ambiguity)
- **Architecture battery** — `planning-artifacts/architecture.md` §D29 (the project's own risk-scored chaos/contract battery) + §D32 (anti-vacuous conformance)

---

**Generated by:** BMad TEA Agent · **Workflow:** `bmad-testarch-test-design` · **Version:** 4.0 (BMad v6)
