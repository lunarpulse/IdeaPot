---
title: 'TEA Test Design → BMAD Handoff Document'
version: '1.0'
workflowType: 'testarch-test-design-handoff'
inputDocuments:
  - _bmad-output/planning-artifacts/prds/prd-IdeaPot-2026-06-20/prd.md
  - _bmad-output/planning-artifacts/architecture.md
  - _bmad-output/planning-artifacts/epics.md
sourceWorkflow: 'testarch-test-design'
generatedBy: 'TEA Master Test Architect'
generatedAt: '2026-06-22'
projectName: 'IdeaPot'
---

# TEA → BMAD Integration Handoff

## Purpose

Bridges TEA's system-level test design with BMAD's epic/story workflow (`create-epics-and-stories`), so the IdeaPot risk model, quality gates, and test strategy flow into implementation planning. IdeaPot already has epics — use this to **enrich** existing stories with quality acceptance criteria, not to regenerate them.

## TEA Artifacts Inventory

| Artifact | Path | BMAD Integration Point |
|---|---|---|
| Test Design — Architecture | `_bmad-output/test-artifacts/test-design-architecture.md` | Epic quality gates, blockers B1–B5, NFR requirements |
| Test Design — QA | `_bmad-output/test-artifacts/test-design-qa.md` | Story acceptance criteria, coverage plan (P0–P3), data-testids |
| Risk Assessment | embedded (R-01…R-22) | Epic risk classification, story priority |
| Progress / working notes | `_bmad-output/test-artifacts/test-design-progress.md` | Full derivation trail |

## Epic-Level Integration Guidance

### Risk References (P0/P1 → epic-level quality gates)

| Epic | Owning risks | Epic quality gate (must hold to close the epic) |
|---|---|---|
| **E1 Foundation** | R-01, R-08, R-11, R-14, R-19 | Golden-master byte-identical replay + drop→rebuild green; hash-chain preimage-tamper green; gate registry enforces build-order |
| **E2 Constitution** | R-06, R-07 | folded==pinned poison-halt; admissibility validator + totality fuzz; capture-resistance sim (evidence-not-proof) |
| **E3 Multiplayer/Access/Delivery** | R-04, R-09, R-15 | Ephemeral-leak canary (auto-RED) + inject-leak mutant; ACL-hidden = absent; delivery-status FSM |
| **E4 Onboarding/Setup** | R-03, R-13 | Redaction canary gate-1 (0 plaintext); read-only mount path-escape fail-closed |
| **E5 Model-Saga/Generation** | R-03, R-10, R-12, R-16 | Replay panic-adapter; egress-redaction (B2); ModelPort cassette suite; ungrounded-not-emitted |
| **E6 Batch Convergence** | R-16 | Grounding hard gate (≥1 ref or not emitted); verifiability floor (B3) |
| **E7 Voting/Consent/Ratification** | R-04, R-05, R-07 | `golden_consensus_log` (8 mutations); fail-closed eligibility; dissent preserved (B4) |
| **E8 Lazy Consensus/Maturity** | R-05, R-14, R-20 | Lazy-consensus differential control; `freeze_before_autonomy` (E8.2 ≤ E8.1a); maturity-revert replay |
| **E9 Grounding Lifecycle** | R-16 | Deprecate→replace reuses consensus; trace-forward gate `TRACE-FWD[5.6→6.x→9.2]` |
| **E10 Provenance DAG/Export** | R-11, R-18, R-20 | Decision-archaeology reachability; export upcaster round-trip; DAG-canvas a11y 0-violations |
| **E11 Session Control** | R-05 (freeze), R-20 | Cost-ceiling-pause vs clock-freeze event distinction; applies-next-round pinning |

### Quality Gates (recommended per epic)

- **Every epic:** every new/changed port ships a **non-vacuous (mutation-tested) conformance suite** from its first commit; stateful ports carry **≥3 adapters**.
- **Determinism-touching epics (E1, E2, E5, E7, E8):** the golden-master replay gate must stay byte-identical on every reducer change.
- **Trust-critical canaries are zero-tolerance (100% pass):** redaction (E4/E5), ephemeral-leak (E3), fail-closed eligibility (E3/E7).

## Story-Level Integration Guidance

### P0/P1 test scenarios → story acceptance criteria (must become ACs)

- **Story 1.2 (codec/hash-chain):** "Replay of a frozen historical log is byte-identical (CI-gated); a non-canonical mutant encoder fails the golden; changing `actor` alone changes the hash." *(P0-001/002/003)*
- **Story 1.3a (ledger/pure fns):** "A Postgres 40001 conflict surfaces and triggers re-decide on fresh state (≤3); `(stream_id,command_id)` is idempotent under concurrent redelivery." *(P1-A01)*
- **Story 2.1/2.2 (interpreter):** "folded_hash == pinned_hash or the round poison-halts; a CAS miss panics (never falls back to current)." *(P1-C01)*
- **Story 3.2 (presence):** "A presence record appearing in events or any durable table fails the build (canary), proven by an inject-leak mutant." *(P0-008)*
- **Story 3.4 (access):** "An unentitled member sees neither content nor comments (absent, not a 403 teaser); an empty/unknown roster passes nothing." *(P0-009, P1-E)*
- **Story 5.1a (redaction):** "A ledger scan returns zero plaintext secrets; a witness confirms a planted secret is scrubbed before persistence." *(P0-007)*
- **Story 5.1c (replay):** "A model is never re-invoked on the replay path (panic-adapter); a positive control proves replay would differ if it were." *(P0-005)*
- **Story 7.3 (consensus):** "`golden_consensus_log` passes 8 single-event-mutation assertions; the consent rule is a pure fold over the pinned `RoundOpened.policy_slice`." *(P1-E01)*
- **Story 8.2 (lazy consensus):** "An item lazy-passes only WITH a confirmed delivery receipt + elapsed window + quorum, and never WITHOUT (differential control); silence during clock-freeze never approves." *(P1-E02)*

### Data-TestId Requirements (web E2E testability — NFR-6 + E2E suites)

Add stable `data-testid` (or accessible-name) hooks so the Leptos UI is keyboard- and test-addressable:
`document-body`, `comment-thread`, `comment-body`, `epistemic-badge`, `ai-draft-marker` (the hueless "✦ AI draft"), `vote-token`, `consensus-meter`, `conflict-card`, `reconciliation-card`, `dag-canvas`, `dag-node`, `degradation-banner`, `presence-indicator`, `clock-freeze-state`. Epistemic tier + consensus state must also be encoded non-color-redundantly (icon/label/shape) per NFR-6.

## Risk-to-Story Mapping

| Risk ID | Category | P×I | Recommended Story/Epic | Test Level |
|---|---|---|---|---|
| R-01 | DATA | 3×3=9 | E1 / 1.2, 1.4 | Golden + Integration |
| R-02 | TECH | 2×3=6 | E1→all / every port | Conformance + Mutation |
| R-03 | SEC | 2×3=6 | E4 / 4.2 · E5 / 5.1a (+ egress B2) | Security + Integration |
| R-04 | SEC | 2×3=6 | E3 / 3.4 · E7 / 7.3 | Unit + Integration/E2E |
| R-05 | BUS | 2×3=6 | E8 / 8.2 · E7 | Integration + Chaos |
| R-06 | TECH | 2×3=6 | E2 / 2.1–2.5 | Unit + Fuzz |
| R-07 | SEC | 2×3=6 | E2 / E7 / E8 (gov v2) | Simulation (evidence-not-proof) |
| R-08 | DATA | 2×3=6 | E1 / 1.3a | Integration (testcontainers) |
| R-09 | DATA | 2×3=6 | E3 / 3.2 | Integration + Mutation |
| R-10 | SEC | 2×3=6 | E1 / 1.6 · E5 / 5.6 | Unit/Conformance + E2E |
| R-11 | DATA | 2×3=6 | E1 / 1.2 · E10 | Unit + Integration |
| R-12 | TECH | 2×3=6 | E5 / 5.1c | Integration |
| R-13 | SEC | 2×3=6 | E4 / 4.5 · E5 | Security + Integration |
| R-14 | OPS | 2×3=6 | cross-epic / 1.1b | CI/Meta |
| R-15 | DATA | 2×2=4 | E3 | Chaos |
| R-16 | BUS | 2×2=4 | E6 (+ B3) | Integration |
| R-17 | PERF | 2×2=4 | post-baseline | k6 perf |
| R-18 | OPS | 2×2=4 | E1 / 1.7a · E10 | a11y (axe + manual) |
| R-19 | TECH | 2×2=4 | E1 | Golden matrix |
| R-20 | DATA | 2×2=4 | E8 / 8.1b · E10 | Integration |
| R-21 | SEC | 1×3=3 | v2 | Integration (seam-inert guard) |
| R-22 | OPS | 3×1=3 | pre-E3 (B1 clarification) | Perf (deferred) |

## Recommended BMAD → TEA Workflow Sequence

1. **TEA Test Design** (`TD`) → produces this handoff (done)
2. **BMAD Create/Update Epics & Stories** → fold the per-story ACs above into the existing epics
3. **TEA ATDD** (`AT`) → red-phase acceptance tests per story (start with P0/P1)
4. **BMAD Implementation** → developers implement test-first
5. **TEA Automate** (`TA`) → expand to the full suite (Suites A–J)
6. **TEA Trace** (`TR`) → traceability matrix + gate decision

## Phase Transition Quality Gates

| From Phase | To Phase | Gate Criteria |
|---|---|---|
| Test Design | Epic/Story update | All P0 risks (R-01) have a mitigation; blockers B1–B5 scheduled ahead of their epics |
| Epic/Story update | ATDD | Stories carry the test-design ACs above; data-testids planned |
| ATDD | Implementation | Failing acceptance tests exist for all P0/P1 scenarios |
| Implementation | Test Automation | All acceptance tests pass; per-port conformance suites non-vacuous |
| Test Automation | Release | Trace matrix ≥ 80% coverage of P0/P1 requirements; no score-9 risk OPEN |
