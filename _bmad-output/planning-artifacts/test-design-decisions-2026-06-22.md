---
title: 'Test-Design Decision Reconciliation — party-mode consensus'
date: '2026-06-22'
status: 'ratified'
decisionRule: 'choose per spec (PRD FR/NFR) and long-term correctness over MVP-shortcut convenience'
participants: ['Winston (architect)', 'Amelia (dev)', 'Murat (test architect)', 'Dr. Quinn (problem solver)', 'John (PM)', 'Paige (tech writer)', 'Sally (UX)']
sourceWorkflow: 'bmad-testarch-test-design → bmad-party-mode'
resolves: ['B1', 'B2', 'B3', 'B4', 'B5', 'cost-ceiling-vs-clock-freeze', 'region-maturity-revert', 'delivery-fault-port']
addsDecisions: ['D49', 'D50', 'D51', 'D52', 'D53', 'D54', 'D55']
inputDocuments:
  - _bmad-output/test-artifacts/test-design-architecture.md
  - _bmad-output/test-artifacts/test-design-qa.md
  - _bmad-output/planning-artifacts/architecture.md
  - _bmad-output/planning-artifacts/prds/prd-IdeaPot-2026-06-20/prd.md
---

# Test-Design Decision Reconciliation (2026-06-22)

A party-mode roundtable resolved the eight open decisions surfaced by the system-level Test Design
(blockers **B1–B5** + three TBD seams). Decided adversarially under the standing rule — **choose per
spec and long-term correctness over MVP-shortcut convenience** — the same rule that ratified D1–D48.
Two rounds reached **unanimous consensus**; the one genuine conflict (B4) resolved after the PM ruled
the product semantics and the dev synthesized the shape. A third round pinned the user-facing surfaces.

**Through-line (every decision enforces it):** the system may be *slow, uncertain, overruled, or
compromised — it may never HIDE which one it is.* This is D16 (Epistemic Conservation: lose certainty,
never manufacture it) applied at every layer.

---

## Ratified Decisions

### B1 — NFR-3 inspection latency  →  **D49**
**DECISION:** Convergence-state inspection reads a **materialized projection** (cache read), pinned at
**P95 ≤ 200 ms** (not the 500 ms NFR-7 parity — you don't size a read by a write's budget). Every
inspection response carries an **`as-of` ledger-sequence watermark**; if the projection lags beyond a
threshold it is labeled **STALE** and **never served as current** (v1, mandatory).
**Per spec:** NFR-3 "inspectable at any time" + NFR-7 budget + D16 (stale-as-current = manufactured
certainty). **Owner:** John (number) · Winston (path constraint) · Murat (oracle). **Land-before:** E1.

### B2 — Utterance egress redaction  →  **D50** (closes D30 open item)
**DECISION:** A **deterministic, bidirectional `RedactionPort`** — egress symmetric to D14/D18 ingress.
Pre-append: redact-in-place + emit an **`EgressRedactionApplied`** epistemic-debt flag, with a **recorded
salt** (byte-identical replay); **no model-based / semantic detection** (it would break replay). Every
utterance is stored as **ciphertext under a per-entry key (reuse D14, do not fork it)**, so a secret
discovered **after** anchoring is removed by **crypto-shred / key-revocation** honored across ledger AND
export — the entry stays byte-identical, the plaintext becomes unrecoverable. **Post-anchor discovery
*automation* is a v1 seam / v2 behavior** (manual operator-triggered revoke in v1).
**Per spec:** NFR-2 immutability (never mutate the ledger), FR-31 export, D14 crypto-shredding, D16
("no secret found" carries 0 assurance — never stamp `verified-clean`). **Owner:** Winston (seam) ·
Security (detector policy) · Amelia (transform). **Land-before:** the export/anchor epic (containment
must exist before any external egress path).

### B3 — Grounding-sufficiency machine floor  →  **D51**
**DECISION:** A **deterministic adapter-time check recorded as a fact** (`SourceSnapshotCaptured`); the
pure fold gates on the recorded result, never a live fetch. The machine asserts **VERIFIABILITY, not
veracity**: (1) the ref resolves (2xx / content-hash present); (2) **mechanical span containment** — the
normalized claim is a contiguous substring within the first 2048 chars **OR** token-overlap (Jaccard) ≥
0.6 of the resolved content. **Strength = f(blast radius)** computed from graph topology (downstream
ratified dependents × maturity), encoded **per-tier as constitution DATA (D33)**. The floor is
**necessary, not sufficient** — semantic sufficiency stays a human judgment (0 machine weight, D16).
**Per spec:** FR-8 (≥1 ref or not emitted, the hard gate stays), D10 two-tier grounding, D16.
**Owner:** Winston + Amelia (checks) · Constitution (tiers as data) · Murat (thresholds).
**Land-before:** E6 grounding/emission.

### B4 — Reasoned-objection / dissent schema  →  **D52**
**DECISION:** A **first-class objection lifecycle** (distinct events, not a ballot field, not a
projection). A *reasoned objection* (FR-45) is a **separate deliberative act** from a Reject/Veto ballot
— it can be raised, withdrawn, or overruled, and may exist **with no vote at all**:
```
VoteCast { proposal_id, region, voter, ballot: Ballot, cast_at }      // NO rationale, NO is_dissent
enum Ballot { Consent, Reject, Abstain }

ReasonedObjection { objection_id, proposal_id, raised_by, region,
                    rationale: RedactedText, supersedes: Option<ObjectionId>, raised_at }

ObjectionResolved { objection_id, cause: ResolutionCause, resolved_at }
enum ResolutionCause {
    Withdrawn { by },
    OverruledBySupermajority { ratification_id, dissenting_vote_cast_ids: Vec<VoteCastId> } }
```
Ratification predicate (D43 fold, new inputs): `ratified(p) := supermajority(p) ∧ no UNRESOLVED
ReasonedObjection`. Rationale lives **once** on the raise event (pinned by `objection_id` + `supersedes`
chain); the overrule is a **recorded relationship**; **overruled ≠ resolved** (the objector was
overpowered, not satisfied). Reproducible **verbatim** and reachable via archaeology (FR-21);
byte-identical replay (the answer is logged, not recomputed). *Quinn's structural principle: the fold
may summarize its OUTPUT but never consume its INPUTS.* *(Dev synthesis: conceded the distinct lifecycle,
held append-only fold + rejected `is_dissent`; collapsed `DissentOverruled` into
`ObjectionResolved::OverruledBySupermajority`.)*
**Per spec:** FR-45 (dissent preserved when overruled), FR-21 (archaeology), NFR-4 (replay), D16.
**Owner:** John (semantics) · Amelia (shapes) · Winston (placement). **Land-before:** E7 voting/
ratification, before the maturity-fold epic. **Migration:** 0010.

### B5 — NFR-5 degradation signal oracles  →  **D53**
**DECISION:** Architecture owns a **per-dependency STATE ENUM oracle** `{healthy | degraded | down |
unknown}` (+ `as-of`); **`unknown`/stale ⇒ degraded, never healthy** (fail-visible). Health is an edge
probe = **PRESENCE** (UNLOGGED, migration 0011), **not a ledger event** (would poison replay). UX
(EXPERIENCE.md) owns the rendered copy. "Degrade visibly" (NFR-5) is a **user-facing acceptance
criterion**, not a log line. **Owner:** Winston (enum) · Sally/UX (copy) · Murat (assertion).
**Land-before:** the foundational ports epic.

### #6 — Cost-ceiling-pause vs clock-freeze  →  **D54**
**DECISION:** **Distinct events** — `CostCeilingEngaged/Released { projected_cost_cents, ceiling_cents }`
(D28) vs `UserFreezeEngaged/Released` (D36) — **folded into ONE derived automation-gate** (automation
runs iff no gate is engaged). Cost is **snapshotted into the event**, never recomputed at replay.
**Authority boundary:** a cost-release may **never** emit a user-freeze-release (the machine must not
synthesize human intent — "silence→yes" at the automation layer). **Per spec:** NFR-4 byte-identical
replay; touches R-01. **Owner:** Winston · Amelia. **Land-before:** E11 (shared E3/E8 region).

### #7 — Region-maturity revert  →  additive note on **D43** (no new ID)
**DECISION:** Maturity `{cold|settled}` stays a **pure FOLD** over the event log; reopen (FR-19) is a
**forward-only `RegionReopened { region_id, cause, by }`** event the fold consumes; **no stored maturity
column/flag**. The word "upcaster" applies **only** to event-schema migration (pure / total / idempotent),
**never** to maturity revert. Maturity dropping on reopen is the system *losing* certainty — exactly what
D16 permits. **Per spec:** D43, NFR-4. **Owner:** Winston · Amelia. **Land-before:** E8 reopen.
**Migration:** 0010.

### #8 — Delivery-fault port  →  **D55** (+ note on D9)
**DECISION:** **One shared `NotificationPort`** FSM `{Queued/Sent/Delivered/Confirmed/Failed}` emitted as
facts; **only `Confirmed` (an inbound positive ack)** satisfies D9 consent — never Sent, Delivered, or a
timeout. The **live FSM lives in the adapter**; the lazy-consensus fold consumes `DeliveryConfirmed/
Failed` **facts** (not live state), preserving replay. **`DeliveryFaultPort`** (seeded drop/delay/reorder)
is defined **once** for E3 + E8 (gate `delivery_fault_seam_shared`). **Per spec:** D9 "silence≠yes",
NFR-4. **Owner:** Winston (port) · Murat (fault battery). **Land-before:** the earlier of E3.5 / E8.2.

---

## User-Facing Signal Contracts (UX — Sally; falsifiability confirmed — Murat)

Every epistemic surface exposes `data-state` + `data-as-of`; **tests bind to the enum/`data-testid`, not
the copy** (Winston's firewall — copy stays UX-owned and changeable). Redundant **non-color** encoding
(shape + label) per NFR-6; **ARIA-live politeness is its own asserted oracle** (carried follow-up).

| Decision | Surface (`data-testid`) | States → honest copy (no euphemism) | Live |
|---|---|---|---|
| **B1** | `convergence-watermark` | `Live · as of #{seq}` / `STALE — last synced #{seq}, {age} ago` / `Not yet synced` | assertive on→stale |
| **B5** | `health-banner-{llm\|mcp\|mount\|daemon\|transport}` | e.g. `Generation unavailable — {provider} unreachable`; `Reconnecting — buffered, not yet delivered`; `unknown ⇒ treating as degraded` | assertive on escalation to `down` |
| **B2** | `egress-redaction-flag` / `egress-redaction-marker` | `Redaction applied — {n} secret(s) removed before saved` / inline `[redacted]` (never `…`, never length) | polite |
| **B4** | `decision-outcome` / `objection-badge` / `archaeology-dissent` | `Passed over objection — {n} dissent preserved`; `OVERRULED by supermajority ({n}/{m}) — rationale preserved` (label, **not** strikethrough); verbatim body | assertive on raise |
| **#8** | `delivery-status` / `consent-tally` | `Delivered & confirmed` / `Sent — awaiting confirmation` / `Unconfirmed — counts as 0`; tally `…{u} unconfirmed (0 weight)` | polite on fail/timeout |

**UX refusals (ratified):** no silent seq auto-tick that launders staleness; no auto-dismiss of a `down`
banner; no "All systems healthy" while any dependency is `unknown`; no reveal-the-secret affordance; no
green "Approved ✓" over an overruled dissent; the word **"notified"** is banned for anything short of
`confirmed`; no quorum bar counting unconfirmed recipients.

**Testability (Murat):** B5 residual 0.6→0.15; B1 0.1; B2 0.15 (assert `flag == bytes-actually-altered`);
B4 0.2 (enumerate the archaeology hook explicitly, dual-surface); #8 0.15 (`consent == state==confirmed`).
ARIA-live politeness must be asserted as a separate attribute on each surface.

---

## Back-Propagation Plan (additive — no D1–D48 renumber)

| # | Doc → additive entry | New append-only event(s) → home | PRD text change |
|---|---|---|---|
| B1 | architecture **D49** (STALE watermark) · PRD **NFR-3** quantified note | `ProjectionStale` marker (derived) | **YES — NFR-3** |
| B2 | architecture **D50** (bidirectional egress RedactionPort + crypto-shred) · note **D30 CLOSED** | `EgressRedactionApplied` + schema-migration slot | no |
| B3 | architecture **D51** (verifiability-not-veracity) · notes D33, D16 | `SourceSnapshotCaptured` | no |
| B4 | architecture **D52** (dissent lineage) · PRD **FR-21** note | `ReasonedObjection`, `ObjectionResolved` — mig 0010 | **YES — FR-21** |
| B5 | architecture **D53** (dependency-health enum oracle) · EXPERIENCE.md copy | health enum projection (presence, 0011) | no |
| #6 | architecture **D54** + notes D28/D36 | `CostCeilingEngaged/Released`, `UserFreezeEngaged/Released` | no |
| #7 | architecture additive note on **D43** (no new ID) | `RegionReopened` — mig 0010 | no |
| #8 | architecture **D55** + note D9 · test-design gate `delivery_fault_seam_shared` | delivery FSM facts + `DeliveryFaultPort` | no |

**PRD text changes in exactly two places:** NFR-3 (B1) and FR-21 (B4). Everything else is
architecture / test-design / UX-doc surface.

**Re-validate after edits:** no D1–D48 renumbered; NFR-3's P95 does not contradict NFR-7; every new
event has a registered upcaster slot; cross-refs (D9/D14/D16/D18/D28/D30/D33/D36/D43) resolve. Then mark
test-design blockers B1–B5 **RESOLVED** with their deciding D-IDs.
