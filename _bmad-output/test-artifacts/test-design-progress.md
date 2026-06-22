---
workflowStatus: 'completed'
totalSteps: 5
stepsCompleted: ['step-01-detect-mode', 'step-02-load-context', 'step-03-risk-and-testability', 'step-04-coverage-plan', 'step-05-generate-output']
lastStep: 'step-05-generate-output'
nextStep: ''
lastSaved: '2026-06-22'
mode: 'system-level'
inputDocuments:
  - _bmad-output/planning-artifacts/prds/prd-IdeaPot-2026-06-20/prd.md
  - _bmad-output/planning-artifacts/architecture.md
  - _bmad-output/planning-artifacts/epics.md
  - _bmad-output/planning-artifacts/implementation-readiness-report-2026-06-22.md
  - _bmad/tea/config.yaml
  - knowledge/risk-governance.md
  - knowledge/probability-impact.md
  - knowledge/test-levels-framework.md
  - knowledge/test-priorities-matrix.md
  - knowledge/nfr-criteria.md
---

# Test Design Progress — IdeaPot (System-Level)

## Step 01 — Detect Mode & Prerequisites

**Mode selected:** System-Level (user-confirmed).

**Rationale:**
- Both PRD/ADR and Epic/Stories exist → workflow priority rule prefers System-Level first.
- File-based fallback agrees: no `implementation-artifacts/sprint-status.yaml` → System-Level.
- Project is implementation-ready (readiness report = READY) but not yet coded; a cross-epic
  risk model + test architecture is the highest-value first artifact.

**Prerequisite check (System-Level) — all satisfied:**
| Requirement | Source | Status |
|---|---|---|
| PRD (FR + NFR) | `planning-artifacts/prds/prd-IdeaPot-2026-06-20/prd.md` | ✅ |
| ADR / decisions | `planning-artifacts/architecture.md` (D1…D46, P0…P8) | ✅ |
| Architecture doc | `planning-artifacts/architecture.md` | ✅ |

**Supporting inputs available:**
- `planning-artifacts/epics.md` (11 epics, stories with acceptance criteria)
- `planning-artifacts/implementation-readiness-report-2026-06-22.md`
- UX designs, briefs, research (competitive, technical-library-adoption)

No halt conditions triggered.

## Step 02 — Load Context & Knowledge Base

**Detected stack:** full-stack Rust (Leptos 0.8 + Axum + Postgres 18 + sqlx; daemon worker;
WASM web). Greenfield — no source/build files yet; tooling config is forward-looking.
`tea_use_playwright_utils: true`, `tea_use_pactjs_utils: false`, `tea_browser_automation: auto`,
`risk_threshold: p1`.

**Artifacts loaded & digested:**
- PRD — FR-1…FR-46, NFR-1…NFR-7 (all NFR thresholds extracted; NFR-3 latency SLA flagged MISSING).
- Architecture — D1…D48, Patterns P0…P8, full Cargo-workspace structure, **and an embedded
  D29 risk-scored chaos/contract battery + D32 anti-vacuous conformance discipline** (the project
  is unusually test-aware; this plan ranks/organizes/extends it rather than inventing from scratch).
- Epics — 11 epics / 57 stories with FR coverage map + cross-epic gate registry (Story-1.1b).
- Readiness report — READY.

**Knowledge fragments loaded (System-Level):** `risk-governance`, `probability-impact`,
`test-levels-framework`, `test-priorities-matrix`, `nfr-criteria`.
**Deferred (load-on-demand for gate/DoD steps):** `test-quality`, `adr-quality-readiness-checklist`.

**Scoring model in force:** score = Probability(1-3) × Impact(1-3); 9→BLOCK/P0, 6-8→MITIGATE/P1,
4-5→MONITOR/P2, 1-3→DOCUMENT/P3. Categories: TECH, SEC, PERF, DATA, BUS, OPS.

**Open testability questions surfaced (carried into Step 03):** NFR-3 observability latency SLA
(MISSING); grounding-sufficiency machine bar (LOOSE); intent-faithful scope (HEURISTIC);
reasoned-objection/dissent schema (TBD); delivery-fault port interface (TBD); region-maturity
replay upcaster (TBD); cost-ceiling vs clock-freeze event distinction (TBD).

## Step 03 — Testability Review & Risk Assessment

### 1. System-Level Testability Review

The architecture's central tension is **trustworthy non-deterministic AI output under an
immutable-audit mandate**. The design is exceptionally test-aware (hexagonal ports, a pure
deterministic core, an explicit D29 chaos/contract battery, and a D32 anti-vacuous conformance
discipline). The concerns below are therefore mostly *seams that must be authored/specified*,
not architectural defects.

#### 🚨 Testability Concerns (actionable)

**Controllability**
- **C-1 (ACTIONABLE) — Utterance egress redaction has no seam.** D14/D18 redact secrets on
  *ingress*, but D30 records an OPEN item: a model may *parrot a secret into its output*, which is
  then frozen as a fact in the tamper-evident, externally-anchored ledger. There is no v1
  controllability seam to inject "model returns a secret" and assert it is caught before append.
  → Define an egress-redaction seam + a fault case before E5. (Feeds risk **R-03**.)
- **C-2 (ACTIONABLE) — Provider-failure cassette corpus does not exist yet.** D32 mandates a third
  "cassette/fault" adapter (recorded 429 / mid-stream disconnect / truncation / malformed tool-call
  / filter transcripts). This corpus is *test data that must be authored* and it gates E5's
  ModelPort suite (battery test #2, score 20).
- **C-3 (ACTIONABLE) — Live-LLM lane policy undefined.** A "gated live-LLM lane" exists, but the
  rule for *which* assertions run against deterministic cassettes vs the live lane is unspecified;
  without it, live-model semantics will leak flaky assertions into gate reliability.

**Observability**
- **O-1 (ACTIONABLE) — NFR-3 has no latency SLA → unfalsifiable.** "Convergence state inspectable
  at any time" has no P50/P95 target, so there is no deterministic threshold to assert. Recommend
  pinning **P95 ≤ 500 ms** (aligned with NFR-7) or an explicit justification. (Feeds **R-22**.)
- **O-2 (ACTIONABLE) — NFR-5 degradation signals need pinned oracles.** "No silent failure / degrade
  visibly" is only testable if each per-dependency signal (banner text, state enum:
  daemon-offline, reconnecting, source-unavailable, …) is a *pinned* contract the test asserts on.
  Otherwise "degraded visibly" is unfalsifiable.
- **O-3 (ACTIONABLE) — Capture-resistance is "evidence, not proof."** The architecture states this
  explicitly. Governance-capture observability is inherently partial; tests assert *mechanism
  invariants* (admissibility, monotonic ratchet, temporal firewall), never real-world capture.
  Must be stated in the plan to prevent a "tests pass ⇒ capture-proof" false-green. (Feeds **R-07**.)

**Reliability**
- **R-1 (ACTIONABLE) — SSI/RLS behavior is not mockable.** Postgres SERIALIZABLE-conflict and RLS
  tests require real Postgres (testcontainers); D32 *disqualifies* a narrowed mock here. Parallel
  isolation needs per-test schema/db. (Feeds **R-08**.)
- **R-2 (ACTIONABLE) — Real-time tests must be clock/fault-driven, never wall-clock.** SSE resume,
  NOTIFY-missed-recovery, convergence-under-loss, and lazy-consensus timing are ordering-sensitive;
  drive them via injected `ClockPort` + `DeliveryFaultPort`/`ChangeFeedPort` test-doubles, never
  `sleep()`, to stay deterministic and parallel-safe.
- **R-3 (ACTIONABLE) — Golden-vector matrix is a maintenance/flake surface.** The
  platform × serde-version × Rust-release golden matrix is essential but must enforce
  "regen only by explicit command," or goldens drift into false reds/greens. (Feeds **R-19**.)
- **R-4 (FYI) — Quarantine the live-LLM and Rekor-network lanes** from the deterministic gate suite
  (separate CI lane + Rekor test-double) so external non-determinism never enters gate reliability.

#### ✅ Testability Assessment Summary (already strong)

- **Controllability is excellent:** every dependency is a hexagonal port (substitutable);
  `ClockPort`/`RngPort`/`IdPort` make time/randomness fully injectable; event-sourcing lets any
  state be seeded by appending events; constitution-as-data seeds policy via `RoundOpened.policy_slice`;
  `DeliveryFaultPort`/`ChangeFeedPort`/`PresencePort` give first-class real-time fault injection.
- **Observability is excellent:** the **replay-diff utility returns the first divergence `seq` as a
  value** (with a positive-control corrupt-a-golden test) — deterministic assertions instead of log
  scraping; typed domain errors carry `{seq, field, expected, got}`; per-stream hash is a single
  deterministic fingerprint; epistemic status is recorded as transition history; cost/provenance are
  queryable facts.
- **Reliability is excellent:** the pure core is perfectly reproducible; per-aggregate-stream
  hash-chains isolate tests; `SELECT … FOR UPDATE SKIP LOCKED` + `(stream_id, command_id)`
  idempotency make jobs parallel-safe; disposable projections support drop→rebuild between tests;
  UNLOGGED presence is physically separated from the durable store.

#### Architecturally Significant Requirements (ASRs)

| ASR | Requirement | Source | Class |
|---|---|---|---|
| ASR-1 | Byte-identical deterministic replay (golden-master) | D1/D3/D11/D13, NFR-4 | **ACTIONABLE** |
| ASR-2 | Append-only tamper-evident ledger (hash-chain + signed checkpoints + Rekor) | D7, NFR-2 | **ACTIONABLE** |
| ASR-3 | Epistemic Conservation — silence/time/citation-count = 0 judgment weight | D16/D8, `Witnessed<T>` | **ACTIONABLE** |
| ASR-4 | Pure `decide`/`evolve`, effects-at-edge, panic-adapter on replay | D30/D34/D29 | **ACTIONABLE** |
| ASR-5 | Constitution-as-data interpreter: total, bounded, folded==pinned, CAS-miss-panics | D33/D33.b | **ACTIONABLE** |
| ASR-6 | Source-inherited **fail-closed** eligibility/access | D22, FR-26/FR-45 | **ACTIONABLE** |
| ASR-7 | Delivery-confirmed, freeze-suppressed lazy-consensus | D9/D36, FR-18/FR-33 | **ACTIONABLE** |
| ASR-8 | Real-time ephemeral/durable separation (zero presence in DAG) | D45, NFR-7 | **ACTIONABLE** |
| ASR-9 | Single sanitizing Shared Renderer, no script execution | D35, FR-34 | **ACTIONABLE** |
| ASR-10 | Secret custody — never in ledger (ingress redaction canary) | D14/D24, FR-39/40 | **ACTIONABLE** |
| ASR-11 | Non-destructive optimistic concurrency (losing edit preserved) | D46, NFR-7 | **ACTIONABLE** |
| ASR-12 | Anti-vacuous conformance (mutation-tested suites, mandatory adversarial scenarios) | D32 | **ACTIONABLE** |
| ASR-13 | Provider-agnostic ModelPort with cassette/fault adapter | D2/D18 | **ACTIONABLE** |
| ASR-14 | Daemon thin-worker capability sandbox (bwrap/seccomp/Landlock; read-only mounts) | D5/D40/D47/D48 | **ACTIONABLE** |
| ASR-15 | NFR-7 real-time perf/capacity targets (P95/P99, 50/100/500, <0.1% drop) | NFR-7/D46 | **ACTIONABLE** (post-baseline) |
| ASR-16 | NFR-6 accessibility — WCAG 2.1 AA, 0 violations on key flows, keyboard-complete DAG | NFR-6 | **ACTIONABLE** |
| ASR-17 | BYO-OIDC identity; per-device daemon credential | D23/D5 | FYI |
| ASR-18 | Single-binary + compose packaging; self-host installer is not an authority | D27/D33.f | FYI |
| ASR-19 | Tailwind + DESIGN.md tokens, hand-built components (no component lib) | UX/D35 | FYI |

---

### 2. Risk Assessment Matrix

Scoring: **score = Probability(1-3) × Impact(1-3)**; 9 → BLOCK/P0, 6-8 → MITIGATE/P1,
4-5 → MONITOR/P2, 1-3 → DOCUMENT/P3. `risk_threshold = p1` ⇒ **P0+P1 are the gating set (14 risks)**.
Owners are role/epic-scoped (no named team yet).

| ID | Cat | Risk | P | I | Score | Pri | Owner (role · epic) | Mitigation / gate | Timeline |
|----|-----|------|---|---|-------|-----|---------------------|-------------------|----------|
| **R-01** | DATA | Reducer/event-schema **version drift** breaks byte-identical replay → silent false-green; invalidates the entire audit/tamper-evidence value prop (NFR-2/4) | 3 | 3 | **9** | **P0** | Determinism/Core · E1 | Golden-master byte-identical replay CI + `reducer_version`/upcaster gates + mutation test of the golden encoder (a non-canonical mutant MUST fail) | **From story 1**, every reducer change |
| **R-02** | TECH | **Vacuous conformance suites** (false-green LSP) — "same suite vs real+mock" proves nothing; every port's correctness becomes illusory | 2 | 3 | **6** | **P1** | QA/Test-Arch · E1→ongoing | D32 meta-gate: mutation-test each conformance suite (inject contract-violating mutant adapter → suite must go red); mandatory adversarial scenarios; disqualify un-expressive mocks | Each port from first commit |
| **R-03** | SEC/DATA | **Secret leakage into immutable/anchored/exported ledger** (API keys/PATs/signing keys) — irreversible disclosure; egress/"model-parrots-a-secret" path is unmitigated in v1 | 2 | 3 | **6** | **P1** | Security · E4/E5 | Redaction canary gate-1 (ledger scan → 0 plaintext; false-negative witness) **+ author the missing egress seam (C-1)** | E4 (story 4.2), E5 (story 5.1a) |
| **R-04** | SEC | **Access fail-open** — empty/unknown roster passing, or ACL-hidden content leaking (teaser wall / existence via presence) | 2 | 3 | **6** | **P1** | Security · E3/E7 | Fail-closed eligibility test (empty/unknown ACL → nothing passes); ACL-hidden = absent (no 403 teaser); ACL-snapshot facts; RLS defense-in-depth | E3 (story 3.4), E7 (story 7.3) |
| **R-05** | BUS/DATA | **Lazy-consensus false auto-approval** (silence→yes) under delivery/timer/dispute race; manufactures consent (violates D16 thesis) | 2 | 3 | **6** | **P1** | Convergence/Gov · E8 | Differential control (passes WITHOUT fault-seam, fails WITH); delivery-confirmed receipts; freeze suppresses timers; `seq(dispute) < seq(timer)` cancels; chaos drop/delay receipts | E8 (story 8.2), gated by E3 delivery infra |
| **R-06** | TECH | **Constitution interpreter non-determinism / poison** (folded≠pinned, CAS-miss fallback, non-total/locale/float, interpreter_version drift) | 2 | 3 | **6** | **P1** | Governance/Constitution · E2 | folded_hash==pinned_hash self-check (perturb→panic); interpreter determinism (fixed-point, no float/map-order/locale); static admissibility validator + validator mutation; totality fuzz | E2 |
| **R-07** | SEC/BUS | **Governance capture-resistance failure** (self-deal, autophagy ratchet, entrenchment bypass) — *bounded: evidence, not proof* | 2 | 3 | **6** | **P1** | Governance · E2/E7/E8 (gov v2) | Temporal firewall, monotonic anti-capture ratchet, liveness-after-amendment, descent hash-chain, sub-threshold-coalition simulation — all **mechanism** invariants only | E2 + as governance layer activates |
| **R-08** | DATA | **SSI conflict mishandled** (blind retry instead of re-decide on fresh state) → lost/duplicated vote/comment intent | 2 | 3 | **6** | **P1** | Ledger/Data · E1 | testcontainers 40001-visible → re-run `decide` on fresh state (≤3); `UNIQUE(stream_id,command_id)` + in-txn dedup; battery test #1 (score 20) | E1 (story 1.3a) + every write path |
| **R-09** | DATA | **Presence/ephemeral data leaks into durable DAG** (NFR-7 zero-leak; integrity + privacy) | 2 | 3 | **6** | **P1** | Real-time · E3 | Ephemeral-leak canary (presence row in events/durable tables → auto-RED, no soft pass) **+ inject-leak mutant** (anti-vacuous); UNLOGGED table physically separate | E3 (story 3.2) |
| **R-10** | SEC | **Sanitizer/XSS bypass in Shared Renderer** — stored XSS reaches another member via comment markdown / mermaid / KaTeX | 2 | 3 | **6** | **P1** | Frontend/Security · E1/E5 | Planted-payload tests (script/event-handler/diagram-injection → rendered-as-text); sanitizer mutant that lets a tag through MUST fail (D35 conformance); CSP | E1 (story 1.6), E5 (AI content) |
| **R-11** | SEC/DATA | **Tamper-evidence weakness** — payload-only preimage, re-hash of upcast form, or missing signed-checkpoint/anchoring | 2 | 3 | **6** | **P1** | Ledger/Security · E1/E10 | Preimage-tamper test (changing `actor` alone changes hash); hash over as-written bytes, upcast only post-verify; signed-checkpoint verify + Rekor anchoring chaos (anchor = separate FSM) | E1 (story 1.2), E10 export |
| **R-12** | TECH | **LLM re-invocation on replay path** imports non-determinism (replay diverges) | 2 | 3 | **6** | **P1** | AI/Model-saga · E5 | Replay panic-adapter (a network call on the replay path is structurally unrepresentable) + positive control (replay WOULD differ if re-called); replay re-reads `GenerationProduced`/`UtteranceRecorded` | E5 (story 5.1c) |
| **R-13** | SEC | **Daemon sandbox / path-escape** — capability worker escapes bwrap/seccomp/Landlock or `..`/symlink-escapes a read-only mount → host compromise / exfiltration | 2 | 3 | **6** | **P1** | Security/Daemon · E4/E5 | Path canonicalize+confine fail-closed tests; sandbox-escape attempts; session-allowlist ∩ capability-manifest intersection (fail-closed); no write path to host | E4 (mounts 4.5), E5 (acquisition) |
| **R-14** | OPS/TECH | **Gate build-order inversion** — a guard (freeze-before-autonomy, redaction canary) lands *after* the risk it guards ⇒ risk shipped unguarded | 2 | 3 | **6** | **P1** | QA/Test-Arch · cross-epic | Story-1.1b fail-closed gate registry enforces order (`freeze_before_autonomy` ⇒ E8.2 ≤ E8.1a; `redaction_canary` gate-1; `license_header_notice`; `delivery_fault_seam_shared`) | Continuous (CI registry) |
| **R-15** | DATA | **Last-Event-ID resume gap / NOTIFY-missed / dropped-event >0.1%** could drop a comment/vote | 2 | 2 | **4** | **P2** | Real-time · E3 | `last_event_id_gap_free`, NOTIFY-missed-recovery, convergence-under-loss tests; seq-reconcile backstop. *Rises to P1 if reconcile coverage is incomplete.* | E3 (`realtime_truth_harness`) |
| **R-16** | BUS | **Weak/insufficient grounding accepted** — hard "≥1 ref or not emitted" gate is strong, but the *sufficiency* bar (does the ref actually support the claim?) is loosely specified | 2 | 2 | **4** | **P2** | AI/Model-saga · E6 | Two-tier: machine verifiability floor (link resolves + claim text present) + human lifecycle; golden grounding cassette + anti-vacuous emit gate. **Needs the sufficiency bar defined (open Q).** | E6 |
| **R-17** | PERF | **NFR-7 latency/capacity unmet at scale** — single-node Postgres job-queue scale caveat; P95/P99/capacity are post-baseline | 2 | 2 | **4** | **P2** | Platform · post-MVP | k6 load/stress/spike/soak vs P95≤500/P99≤1s/vote≤750/reconnect≤2s + capacity 50/100/500; baseline first | After functional baseline |
| **R-18** | OPS | **NFR-6 accessibility regressions** — 0-violation gate, keyboard-complete DAG canvas (hard), non-color-redundant epistemic badges | 2 | 2 | **4** | **P2** | Frontend/A11y · E1/E10 | axe-core 0-violations CI on key flows + manual keyboard audit of the DAG canvas pan/zoom/time-scrub; ARIA live-region delta announcements | E1 (a11y gate 1.7a), E10 (DAG) |
| **R-19** | TECH/OPS | **Golden-vector matrix flake/maintenance** across platform × serde × Rust release | 2 | 2 | **4** | **P2** | QA/Test-Arch · E1 | "Regen only by explicit command"; CI matrix; treat unexpected drift as red, never auto-accept | E1 |
| **R-20** | DATA | **Region-maturity revert / export upcaster** correctness (reopen un-ratifies; cross-version export) | 2 | 2 | **4** | **P2** | Convergence · E8/E10 | Maturity-as-fold replay tests; upcaster total+idempotent property tests; export schema-version round-trip | E8 (8.1b), E10 |
| **R-21** | SEC/TECH | **MCP/skills invocation seam activated without gates** (deferred behavior leaking untrusted tool output past sanitize/redact/capability-gate) | 1 | 3 | **3** | **P3** | AI · v2 | Keep invocation deferred behind `McpClientPort` seam; when activated, treat results as machine-asserted + redacted + sanitized + capability-gated; guard test that the seam stays inert in v1 | v2 |
| **R-22** | OPS | **NFR-3 observability latency SLA undefined → untestable** (spec gap, not a runtime failure) | 3 | 1 | **3** | **P3** | PM/Architect · pre-E3 | **Clarification, not a test:** define P95 for state-projection updates (recommend ≤500 ms) so NFR-3 becomes gateable | Before E3 |

**Distribution:** P0 = 1 · P1 = 13 · P2 = 6 · P3 = 2 (22 risks). The high P1 count reflects a
determinism/trust-critical greenfield where the architecture's own named keystones *are* the risks;
nearly every P1 already has a designed gate — the test-design job is to make those gates real,
anti-vacuous, and correctly ordered.

---

### 3. NFR Planning Assessment

> **Boundary:** this *plans* NFR validation; it does not assess PASS/CONCERNS/FAIL. Run `nfr-assess`
> once implementation evidence exists. Per `nfr-criteria`, undefined thresholds **default to CONCERNS**.

| NFR | Category | Threshold | Status | Planned evidence source | Risk |
|-----|----------|-----------|--------|-------------------------|------|
| **NFR-1** | PERF | "soft-real-time"; concrete values inherited from NFR-7; general "few-second" baseline | **UNKNOWN** (general baseline) → clarification | SSE propagation timing; subsumed by NFR-7 k6 | R-17 |
| **NFR-2** | SEC/DATA | Append-only + hash-chain + signed checkpoints + external anchoring, CI-gated | **STATED** | Hash-chain golden vectors; preimage-tamper test; signed-checkpoint verify; Rekor anchoring chaos; export verify-chain | R-11 |
| **NFR-3** | OPS/TECH | "inspectable at any time" — **no latency SLA** | **UNKNOWN** → clarification (recommend P95 ≤ 500 ms) | Projection-update latency test *once SLA defined* | R-22 |
| **NFR-4** | DATA/TECH | Byte-identical replay, CI-gated; models replayed-not-reinvoked | **STATED** | Golden-master replay; drop→rebuild→byte-identical; panic-adapter; clock-as-input replay mutant | R-01, R-12 |
| **NFR-5** | OPS/TECH | "No silent failure" — per-dependency degraded behavior + observable signal (matrix) | **STATED** (needs pinned UI/state oracles — O-2) | Fault injection per dependency (LLM/mount/daemon/transport/SSI) asserting the named signal | O-2 |
| **NFR-6** | OPS/BUS | WCAG 2.1 AA; **0 violations on key flows**; keyboard-complete incl. DAG; non-color-redundant | **STATED** | axe-core CI (0-violations) + manual keyboard audit of DAG canvas; ARIA live-region assertions | R-18 |
| **NFR-7** | PERF/DATA | P95≤500ms / P99≤1s / vote≤750ms / reconnect≤2s; cap 50/100/500; dropped<0.1%; **zero presence in DAG** | **STATED** | k6 load/stress/spike/soak + `realtime_truth_harness` + ephemeral-leak canary | R-17, R-09, R-15 |

**Cross-cutting invariant-NFRs** (functional invariants with NFR weight — already in the FR set and
risk register, listed here for NFR traceability): secret-custody-never-in-ledger (R-03),
sanitization/no-script (R-10), fail-closed eligibility (R-04), silence≠approval-during-freeze (R-05),
no-hallucination/ungrounded-not-emitted (R-16), zero-presence-leak (R-09).

**NFR gaps converted to clarification items / risks:** NFR-1 general baseline (R-17), NFR-3 latency
SLA (R-22, blocks NFR-3 test design), NFR-5 per-dependency signal oracles (O-2).

---

### 4. Risk Findings Summary

- **One P0 blocker — R-01 (determinism/replay drift).** It is the keystone: if byte-identical replay
  is not continuously gated, the entire immutable-audit value proposition (NFR-2/4) silently rots into
  false-green, and consensus/lazy-approval outcomes become non-reproducible. The golden-master CI +
  mutation-of-the-golden-encoder must exist **from the first story**.
- **The P1 band clusters into five trust-critical themes:** (a) *determinism integrity* — R-02
  (vacuous conformance), R-08 (SSI), R-12 (LLM replay), R-11 (tamper-evidence); (b) *secret & content
  safety* — R-03 (secret-in-ledger, incl. the unmitigated egress seam), R-10 (XSS); (c) *access &
  consent* — R-04 (fail-open), R-05 (lazy-consensus false yes); (d) *governance substrate* — R-06
  (interpreter), R-07 (capture-resistance, evidence-not-proof); (e) *integrity of the real-time/data
  paths & process* — R-09 (presence-in-DAG), R-13 (sandbox escape), R-14 (gate build-order).
- **Two anti-vacuous meta-risks dominate confidence:** R-02 and R-14. If conformance suites are
  vacuous or gates land out of order, *every other green is untrustworthy*. These get first-class
  emphasis in the coverage plan.
- **Highest-leverage open questions (must be answered to make tests real):** NFR-3 latency SLA (R-22),
  grounding-sufficiency machine bar (R-16), utterance-egress redaction seam (C-1), NFR-5 degradation
  signal oracles (O-2), reasoned-objection/dissent schema, delivery-fault port interface,
  region-maturity revert upcaster, cost-ceiling vs clock-freeze event distinction.

## Step 04 — Coverage Plan & Execution Strategy

**Design principle:** the architecture already names ~30 CI gates (D29) + anti-vacuous conformance
(D32). This plan **organizes, risk-ranks, levels, and fills the gaps** — it does not re-invent them.
Test levels for this Rust stack: **Unit/Domain** (pure `decide`/`evolve`, `cargo test`+proptest) ·
**Golden/Property** (canonical vectors, golden-master replay, fuzz) · **Integration** (testcontainers
Postgres, job queue, changefeed, SSE) · **Conformance/Contract** (per-port suites + Pact WS) ·
**E2E** (Leptos/Playwright journeys) · **Chaos/Fault** · **NFR** (k6, axe-core, scans). The
**duplicate-coverage guard** pushes logic to Unit, contracts to Integration/Conformance, and reserves
E2E for true user journeys.

### 1. Coverage Matrix (risk- & ASR-driven, level-balanced)

> ID scheme `SL-<Suite><n>`. "Lvl" = primary level. Each row cites the risk/ASR it discharges and the
> story/gate home. Anti-vacuous controls (mutation/positive-control) are called out where they apply.

#### Suite A — Determinism Spine  *(ASR-1/2/4; R-01, R-08, R-11, R-12, R-19)*
| ID | Scenario | Lvl | Pri | Anti-vacuous control | Home |
|----|----------|-----|-----|----------------------|------|
| SL-A1 | Canonical-codec golden vectors per event/VO (input→bytes→SHA-256), platform×serde×rust matrix | Golden | **P0** | mutant encoder (HashMap order / `skip_serializing_if`) MUST fail | Story 1.2 |
| SL-A2 | Hash-chain preimage tamper — changing `actor` alone changes the hash; `prev_hash` in preimage | Unit | **P0** | — | 1.2 / R-11 |
| SL-A3 | Golden-master byte-identical replay of a frozen historical log on every reducer change | Golden+Int | **P0** | corrupt-a-golden positive control (replay-diff pinpoints `seq`) | R-01 |
| SL-A4 | Drop projections → rebuild → byte-identical | Int | **P0** | — | R-01 |
| SL-A5 | Replay **panic-adapter** — a network/model call on the replay path is unrepresentable | Int | **P0** | positive control: replay WOULD differ if re-called | R-12 |
| SL-A6 | `now()`-in-`decide` clock-as-input replay | Unit | **P0** | a `now()`-in-`decide` mutant MUST fail | R-12 |
| SL-A7 | SSI 40001 → re-decide on fresh state (testcontainers; visible conflict; ≤3) | Int | P1 | narrowed mock DISQUALIFIED (real PG only) | Story 1.3a / R-08 |
| SL-A8 | `(stream_id,command_id)` UNIQUE + in-txn dedup under concurrent redelivery | Int | P1 | — | R-08 |
| SL-A9 | Upcaster total+idempotent; upcast applied only post-hash-verify (never re-hash) | Property | P1 | mutation-test upcasters | R-01/R-11 |
| SL-A10 | `decide↔evolve` consistency (stateful proptest); Decimal-scale normalize; float-deny in consensus | Unit/Prop | P1 | type-level float deny | R-01 |

#### Suite B — Anti-Vacuous Conformance Meta-Gate  *(ASR-12; R-02, R-14)* — **confidence keystone**
| ID | Scenario | Lvl | Pri | Anti-vacuous control | Home |
|----|----------|-----|-----|----------------------|------|
| SL-B1 | One reusable conformance suite per port (Model/Ledger R-W/JobQueue/KeyStore/Notification/Presence/ChangeFeed/DeliveryFault/Anchoring/Acquisition/ContentRender/Authorization/Clock-Rng-Id) | Conf | P1 | — | D32 |
| SL-B2 | **Mutation-test each suite** — inject a contract-violating mutant adapter; suite must go RED | Mutation | P1 | *this is the meta-gate* | R-02 |
| SL-B3 | Required adversarial scenario per stateful port (e.g. JobQueue two-claimers-one-wins); un-expressive mock DISQUALIFIED, not passed | Conf | P1 | — | R-02 |
| SL-B4 | Third **cassette/fault** adapter mandatory for stateful ports (registry presence check) | Meta | P1 | — | R-02 |
| SL-B5 | **Gate build-order registry** CI — `freeze_before_autonomy` (E8.2≤E8.1a), `redaction_canary` (gate-1), `delivery_fault_seam_shared`, `license_header_notice` | CI/Meta | P1 | a guard merged after the code it guards = RED | R-14 |

#### Suite C — Governance Substrate (Constitution Interpreter)  *(ASR-5; R-06, R-07)*
| ID | Scenario | Lvl | Pri | Note | 
|----|----------|-----|-----|------|
| SL-C1 | `folded_hash == pinned_hash` self-check (perturb → poison-halt) | Unit | P1 | |
| SL-C2 | Interpreter determinism — fixed-point, no float/map-order/locale | Unit | P1 | |
| SL-C3 | Static admissibility validator (majority negative cases) + validator mutation | Unit/Mut | P1 | |
| SL-C4 | Policy-input event-sourcing positive control (live-state read → replay diverges) | Int | P1 | |
| SL-C5 | Descent hash-chain (4 break kinds rejected, clean accepted); CAS-miss panics (no fallback) | Unit | P1 | |
| SL-C6 | Temporal firewall (self-deal rejected; benign next-round passes); monotonic anti-capture ratchet | Unit/Prop | P1 | |
| SL-C7 | Liveness-after-amendment (admissible chain never bricks); totality fuzz (bounded halt) | Prop/Fuzz | P1 | |
| SL-C8 | Capture-resistance simulation (sub-threshold coalition cannot unilaterally ratify) | Sim | P1 | **labeled "evidence, not proof"** (R-07) |

#### Suite D — AI / Trust Boundary  *(ASR-13; R-03, R-12, R-16)*
| ID | Scenario | Lvl | Pri | Note |
|----|----------|-----|-----|------|
| SL-D1 | ModelPort provider-failure cassette suite (disconnect/429/truncation/malformed/filter/retry-dup) | Conf/Chaos | P1 | corpus must be **authored** (C-2); battery #2 |
| SL-D2 | **Redaction canary gate-1** — ledger scan → 0 plaintext secret; false-negative witness | Sec/Int | P1 | R-03 |
| SL-D3 | **Egress redaction** — model returns a secret → caught before append | Int | P1 | **needs new seam (C-1)**; R-03 |
| SL-D4 | Ungrounded-proposal-not-emitted | Int | P1 | plant ungrounded→rejected; grounded→accepted+rendered (anti-vacuous); R-16 hard gate |
| SL-D5 | Grounding verifiability floor (link resolves + claim text present) golden cassette | Int | P2 | **needs sufficiency bar defined**; R-16 soft bar |
| SL-D6 | mid-token-no-commit (interrupted generation commits nothing); cost-as-facts recorded | Int | P1/P2 | |

#### Suite E — Access & Consent  *(ASR-6/7; R-04, R-05)*
| ID | Scenario | Lvl | Pri | Note |
|----|----------|-----|-----|------|
| SL-E1 | Fail-closed eligibility — empty/unknown roster → nothing passes (pure fold) | Unit | P1 | R-04 |
| SL-E2 | ACL-hidden = absent (no 403 teaser; content+comments invisible) | Int/E2E | P1 | R-04 |
| SL-E3 | Eligibility frozen at round-open — later ACL mutation never changes a past round | Int | P1 | R-04 |
| SL-E4 | `golden_consensus_log` — 8 single-event-mutation assertions (threshold/quorum/veto/eligibility/fail-closed/replay/bootstrap) | Golden | P1 | R-05 |
| SL-E5 | Lazy-consensus **differential control** — passes WITH confirmed delivery+window+quorum; NOT without | Int/Chaos | P1 | R-05 |
| SL-E6 | Freeze suppresses timers — silence during clock-freeze never approves; `seq(dispute)<seq(timer)` cancels | Int/Unit | P1 | R-05 |
| SL-E7 | NotificationPort delivery-confirmation chaos (drop/delay/dup/reorder → no false auto-approve) | Conf/Chaos | P1 | battery #4 |
| SL-E8 | Reasoned-objection/dissent preserved when overruled & reachable in archaeology; vote `(member,round)` uniqueness + idempotency | Int | P1 | **needs dissent schema** |

#### Suite F — Real-Time Integrity  *(ASR-8/11; R-09, R-15)*
| ID | Scenario | Lvl | Pri | Note |
|----|----------|-----|-----|------|
| SL-F1 | **Ephemeral-leak canary** — presence row in events/durable tables → auto-RED | Int/Mut | P1 | + inject-leak mutant (anti-vacuous); R-09 |
| SL-F2 | `last_event_id_gap_free` resume; ephemeral frames carry no `id:` | Int/Unit | P1/P2 | R-15 |
| SL-F3 | NOTIFY-missed-recovery (seq-reconcile backstop); convergence-under-loss (<0.1% dropped, no lost vote) | Chaos | P2 | R-15; rises to P1 if reconcile coverage thin |
| SL-F4 | Optimistic concurrency non-destructive — 409→rebase, losing edit preserved side-by-side | Int/E2E | P1 | NFR-7 |
| SL-F5 | `realtime_truth_harness` umbrella (drive via ClockPort+DeliveryFaultPort, never `sleep`) | Int | P1 | R-2 testability |

#### Suite G — Security / Custody / Sandbox  *(ASR-9/10/14; R-03, R-10, R-13)*
| ID | Scenario | Lvl | Pri | Note |
|----|----------|-----|-----|------|
| SL-G1 | Sanitizer planted-payload (script/event-handler/mermaid/KaTeX → rendered as text, no exec) | Unit/Conf | P1 | sanitizer-mutant-that-lets-a-tag-through MUST fail; R-10 |
| SL-G2 | No active content reaches another member (CSP, cross-member isolation) | E2E | P1 | R-10 |
| SL-G3 | Path canonicalize+confine fail-closed (`..`/symlink-escape rejected); sandbox-escape attempts (bwrap/seccomp/Landlock) | Sec/Int | P1 | R-13 |
| SL-G4 | Session-allowlist ∩ capability-manifest intersection (fail-closed; neither widens); no host write path | Int | P1 | R-13 |
| SL-G5 | Secret fields write-only (never echoed); no-implicit-owner (no governance event carries creator=wizard/admin) | Int | P1 | R-03/R-04/D33.f |
| SL-G6 | License-header + NOTICE present for vendored codex/rustain code (`cargo-deny`/`cargo-about`) | CI | P1 | `license_header_notice` gate |

#### Suite H — Tamper-Evidence, Provenance & Export  *(ASR-2; R-11, R-20)*
| ID | Scenario | Lvl | Pri | Note |
|----|----------|-----|-----|------|
| SL-H1 | Signed-checkpoint verify on raw bytes; genesis integrity / start-refusal on tamper | Int | P1 | R-11 |
| SL-H2 | AnchoringPort (Rekor) chaos — pre-anchor facts valid; anchor = separate FSM event; Rekor-down tolerated | Chaos | P2 | Rekor test-double; R-11 |
| SL-H3 | Decision-archaeology reachability — applied change → originating comments/variants/evidence/votes | Int/E2E | P1 | FR-21 |
| SL-H4 | Export reproducibility + schema upcasters (lossless causal links, round-trip); region-maturity revert replay | Int | P2 | R-20 |
| SL-H5 | Ignored-warning recorded but non-blocking | Int | P2 | FR-22 |

#### Suite I — Core User Journeys (E2E)  *(P1/P2)*
| ID | Scenario | Lvl | Pri | Note |
|----|----------|-----|-----|------|
| SL-I1 | Import BMAD artifact → stable spans; re-import = new version (no silent overwrite) | E2E | P1 | FR-1 |
| SL-I2 | Anchor rich-markdown comment to span; survives applied change (re-anchor/orphan tray) | E2E | P1 | FR-2/D4 |
| SL-I3 | Real-time multiplayer — two members, no collision, soft-real-time propagation | E2E | P1 | FR-3 |
| SL-I4 | **Thesis journey** — clarify → propose → variant/conflict → vote(budget) → apply/carry-over → ratify → milestone | E2E | P1 | the product proof |
| SL-I5 | Comment-as-prompt — `@ai`/`/draft` → hueless "✦ AI draft" marker; cold direct vs settled→proposal | E2E | P2 | FR-43 |
| SL-I6 | Onboarding/Setup & Health — providers + non-billable checks; secrets not in ledger; no authority conferred; DAG archaeology canvas | E2E | P2 | FR-38/39/21 |

#### Suite J — NFR Validation  *(R-17, R-18, NFR-5)*
| ID | Scenario | Lvl | Pri | Note |
|----|----------|-----|-----|------|
| SL-J1 | k6 load/stress/spike/soak vs NFR-7 (P95≤500/P99≤1s/vote≤750/reconnect≤2s; cap 50/100/500; dropped<0.1%) | Perf | P2 | post-baseline; Nightly/Weekly |
| SL-J2 | axe-core 0-violations on key flows + manual keyboard audit of DAG canvas (pan/zoom/time-scrub) | A11y | P2 | NFR-6/R-18 |
| SL-J3 | NFR-5 degradation matrix fault-injection (LLM/mount/daemon/transport/SSI → the **named** observable signal) | Int/E2E | P1 | O-2: signal oracles must be pinned |
| SL-J4 | NFR-3 projection-update latency | Perf | P2 | **BLOCKED on SLA definition** (R-22) |

### 2. NFR Coverage & Evidence Plan (concise)

| NFR | Validation scenario | Tool / level | Evidence artifact for `nfr-assess` | Blocker |
|-----|---------------------|--------------|------------------------------------|---------|
| NFR-2 tamper-evidence | SL-A1/A2, SL-H1/H2 | golden + integration + Rekor chaos | golden-vector report; chain-verify log; anchoring FSM trace | — |
| NFR-4 byte-identical replay | SL-A3/A4/A5/A6 | golden-master + testcontainers | replay-diff report (0 divergence); drop→rebuild log | — |
| NFR-5 graceful degradation | SL-J3 | fault-injection int/E2E | per-dependency signal assertions | **O-2: pin signal oracles** |
| NFR-6 accessibility | SL-J2 | axe-core CI + manual | axe 0-violations report; keyboard-audit checklist | — |
| NFR-7 real-time perf/integrity | SL-J1, SL-F1–F5 | k6 + realtime_truth_harness | k6 summary.json (P50/P95/P99, drop-rate); canary result | needs functional baseline |
| NFR-1 soft-real-time (general) | subsumed by NFR-7 | k6/SSE timing | — | **clarify general baseline** |
| NFR-3 inspectable-any-time | SL-J4 | perf (projection latency) | latency percentile report | **BLOCKED: no SLA (R-22)** |

> NFR PASS/CONCERNS/FAIL is **deferred to `nfr-assess`** once implementation evidence exists. Undefined
> thresholds (NFR-1 general, NFR-3) default to **CONCERNS** until clarified.

### 3. Execution Strategy (PR / Nightly / Weekly)

- **PR (target < 15 min):** all Unit/Domain + Golden vectors + Property (bounded) + Conformance suites
  + their **mutation meta-gate** + fast Integration (testcontainers: SSI, idempotency, ephemeral-leak
  canary, redaction canary, fail-closed eligibility, `golden_consensus_log`). The determinism +
  anti-vacuous core is **non-negotiable on every PR** — it is the project's truth substrate.
- **Nightly:** full Chaos/fault battery (provider-failure, delivery-confirmation, NOTIFY-missed,
  convergence-under-loss, Rekor anchoring), interpreter totality fuzz, full cross-platform golden
  matrix, E2E journeys (Suite I), NFR-5 degradation matrix.
- **Weekly / pre-release:** k6 perf (Suite J1, post-baseline), soak, capture-resistance simulation
  (Suite C8), full upcaster corpus, license/NOTICE audit.
- **Per architecture:** conformance + chaos accompany each port **from its first commit** — tests are
  not a trailing phase. Tests are clock/fault-driven, never wall-clock (`sleep` is banned in this suite).

### 4. Resource Estimates (ranges — distributed test-infra-as-you-build, not a QA phase)

| Band | Scope | Estimate |
|------|-------|----------|
| **P0** | Determinism harness, golden-master/replay, canonical vectors, panic-adapter, redaction & ephemeral-leak canaries | **~50–80 h** (foundational infra, front-loaded E1–E2) |
| **P1** | 13 P1 risk suites (conformance meta-gate, governance interpreter, consensus/lazy-consensus, access fail-closed, sanitizer, sandbox, tamper-evidence, thesis E2E, NFR-5) | **~120–200 h** (spread E1–E11) |
| **P2** | Real-time resilience tail, grounding soft-bar, export/maturity, k6 perf, a11y, secondary E2E | **~45–85 h** |
| **P3** | MCP-seam-inert guard; NFR-3 latency (post-SLA) | **~4–10 h** |
| **Total** | | **~220–375 h**, distributed across the E1→E11 build (the harness ≈ 2–3 focused weeks up front) |

### 5. Quality Gates

- **P0 pass rate = 100%** — determinism/replay (SL-A*), redaction canary (SL-D2), ephemeral-leak canary
  (SL-F1), fail-closed eligibility (SL-E1), golden-master, hash-chain preimage. Any RED blocks merge.
- **P1 pass rate ≥ 95%**; **all P0+P1 risk gates implemented *and mutation-verified non-vacuous* before
  the feature they guard merges** (build-order, SL-B5).
- **Conformance:** every port has a non-vacuous (mutation-tested) suite; stateful ports have **≥3
  adapters** (narrowed mock + real-testcontainers + cassette/fault).
- **Coverage emphasis:** mutation-adequacy on the pure `domain` core over raw line %; targets domain
  ≥ 90%, application ≥ 80% as secondary signals (P0/P1 logic).
- **NFR:** evidence artifact identified for every in-scope NFR; PASS/CONCERNS/FAIL deferred to
  `nfr-assess`. NFR-3 and NFR-1-general carry **CONCERNS** until thresholds are pinned.
- **Release rule:** no score-9 (R-01) OPEN; no unresolved P0+P1 without an approved, time-boxed waiver.

## Step 05 — Generate Outputs & Validate

**Execution mode:** sequential (single-worker). Config `tea_execution_mode: auto`; resolved to sequential
because all synthesized content was already in-context and the two system-level docs must stay
mutually consistent (parallel generation would only add reconciliation risk).

**Outputs written (System-Level → two docs + handoff):**
- `_bmad-output/test-artifacts/test-design-architecture.md` (concerns/WHAT-WHY; Architecture/Dev contract)
- `_bmad-output/test-artifacts/test-design-qa.md` (recipe/HOW; QA coverage plan P0–P3)
- `_bmad-output/test-artifacts/test-design/IdeaPot-handoff.md` (BMAD `create-epics-and-stories` bridge)

**Validation against `checklist.md` — PASS (self-validated):**
- Prerequisites (system-level): PRD+ADR+architecture present, requirements testable ✔
- Risk: 22 genuine risks, categorized TECH/SEC/PERF/DATA/BUS/OPS, P(1-3)×I(1-3) scored, ≥6 flagged,
  mitigations+owners+timelines, residual/evidence-not-proof noted ✔
- NFR planning: 7 NFRs categorized; thresholds extracted; UNKNOWNs (NFR-3, NFR-1-general) marked,
  not guessed; converted to risks/blockers; evidence sources identified ✔
- Coverage: atomic scenarios, levels selected, duplicate-guard applied, P0–P3 assigned, NFR mapped,
  execution order defined ✔
- Architecture doc: actionable-first (Quick Guide 🚨/⚠️/📋, risks ≥6 at top, concerns then summary),
  no test code, no QA-only sections ✔
- QA doc: Dependencies near top, playwright-utils example (web E2E) + Rust example, Risk table with
  "QA Test Coverage", P0–P3 with "priority ≠ timing" note, Execution by tool type, interval estimates,
  Entry/Exit, Tooling, Interworking ✔
- Cross-doc consistency: shared R-IDs, P-levels, B-IDs, date/author/project ✔
- Handoff: inventory paths, epic/story guidance, risk-to-story map, phase gates ✔
- Hygiene: no orphaned browser/CLI sessions (none launched); all artifacts under `{test_artifacts}/` ✔

**Open assumptions carried to the team:** blockers B1–B5 (NFR-3 SLA, egress seam, grounding floor,
dissent schema, NFR-5 signal oracles) must be decided ahead of their epics; NFR-7 numeric validation
is post-baseline; capture-resistance is mechanism-evidence, not proof.

**Status:** COMPLETED.
