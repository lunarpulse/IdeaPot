---
stepsCompleted: [1, 2, 3, 4, 5, 6, 7, 8]
lastStep: 8
status: 'complete'
completedAt: '2026-06-21'
updated: '2026-06-21'
inputDocuments:
  - _bmad-output/planning-artifacts/prds/prd-IdeaPot-2026-06-20/prd.md
  - _bmad-output/planning-artifacts/briefs/brief-IdeaPot-2026-06-20/brief.md
  - _bmad-output/planning-artifacts/briefs/brief-IdeaPot-2026-06-20/addendum.md
  - _bmad-output/brainstorming/brainstorming-session-2026-06-20-001.md
workflowType: 'architecture'
project_name: 'IdeaPot'
user_name: 'Lunarpulse'
date: '2026-06-20'
---

# Architecture Decision Document

_This document builds collaboratively through step-by-step discovery. Sections are appended as we work through each architectural decision together._

## Project Context Analysis

### Requirements Overview

**Functional Requirements (32 across 10 features):**
- Canvas & multiplayer commenting (FR-1–3): real-time collaborative document surface with span-anchored comments.
- Async clarification (FR-4–6): per-comment intent/blast-radius resolution as a precondition to convergence.
- Batch convergence & proposals (FR-7–9): Synthesizer generates source-grounded, intent-faithful Change Proposals in batches.
- Variants & conflict mediation (FR-10–12): fact-grounded alternative generation, no AI-picked winner.
- Voting & weighted consensus (FR-13–16): dual votable objects, finite vote budget, evidence × intensity × relevance weighting against a configurable threshold (default 75%).
- Convergence state machine (FR-17–19, FR-32): partial convergence, lazy consensus, localized reopen, section ratification → document milestone.
- Provenance DAG (FR-20–22, FR-31): immutable, traceable, exportable; ignored-warning records.
- Context Curator (FR-23–24): relevance-scoped, source-grounded context assembly within ACL boundaries.
- BMAD adapter & local daemon (FR-25–28): import, source-inherited access, context acquisition, intelligence-tiered model routing.
- Grounding verification & lifecycle (FR-29–30): human-verified grounding, deprecation→replacement consensus, comment-sourced grounding traces.

**Non-Functional Requirements:**
- NFR-1 soft-real-time propagation; NFR-2 append-only/tamper-evident provenance; NFR-3 always-inspectable convergence state; NFR-4 reproducible state transitions; NFR-5 graceful degradation (record without fabricating when models unavailable).

**Scale & Complexity:**
- Primary domain: full-stack (web client + real-time backend + local daemon + LLM orchestration).
- Complexity level: high.
- Estimated architectural components: web client, real-time collaboration service, append-only event/fact ledger (provenance), deterministic convergence/projection engine, agent orchestrator, model-routing layer, local daemon (acquisition + BMAD adapter), auth/ACL-inheritance layer.

### Technical Constraints & Dependencies

- Append-only event/fact ledger + deterministic fold mandated by NFR-2/NFR-4 + FR-20/31 (NOT full event-sourcing/CQRS — see D1).
- Hybrid web↔daemon topology (FR-25–28); daemon runs inside the team trust boundary (self-hosted).
- Source-inherited access control from git/URL/wiki ACLs (FR-24/26) — do not reinvent authz.
- Provider-agnostic LLM routing with cheap/frontier tiers split by task type (FR-28); graceful degradation (NFR-5).
- Deployment: OSS core + commercial hosting + self-hosted.

### Cross-Cutting Concerns Identified

- Event/fact ledger & projections (provenance integrity, deterministic replay, export).
- Non-determinism containment (LLM, clock, RNG) — the system's central architectural tension.
- Real-time multiplayer awareness vs. deliberate batch convergence (two separate layers).
- Trust boundary & privacy (ACL inheritance, local-only sensitive context).
- LLM provider abstraction + cost-aware routing.
- Epistemic honesty of the immutable record (never fabricate certainty).

### Architecture Decision Ledger (party-mode consensus — Winston, Amelia, Murat, Dr. Quinn)

_Two-round adversarial party-mode, ratified under the user's decision rule: **choose per spec (PRD/NFRs) and long-term correctness over MVP-shortcut convenience.** All decisions reached unanimous RATIFY (with the amendments folded in below). The central finding: the load-bearing tension is **trustworthy non-deterministic AI output under an immutable-audit mandate** — NOT the web↔daemon split (a solved pattern)._

**D1 — Spine: append-only fact ledger + deterministic fold (not full CQRS).** Postgres; append-only `events` table + mutable projection tables written in one SERIALIZABLE transaction. **Projections are disposable cache; the ledger is the only source of truth** and must rebuild projections 100% (CI gate: drop projections → rebuild → byte-identical). Replay = re-read recorded facts, never re-run agents.

**D2 — LLM output as frozen machine-asserted utterance (never a grounded "fact").** Pin model id/version, prompt + `prompt_template_version`, `tokenizer_id`, sampling params, `tool_call_results`, `provider_response_id`, `finish_reason`, retrieved-context **content-hash**, and the **exact output**, plus a bundle `canonical_hash`. Inputs are *provenance*, not a reproduction recipe. Schema comment must state: "this is what the model *said*, not what is *true*."

**D3 — Reducer purity seam (keystone).** `reduce(state, event)` is pure; all I/O (LLM, clock, RNG, ID) is injected via ports and recorded as events *before* entering the log. Enforced by module-boundary lint (reducer crate forbids `std::time`/`fs`/`rand`/net imports).

**D4 — No OT/CRDT (until free-text co-edit is a real feature).** Document body mutates only via applied Change Proposals (single-writer). Comments are append-only annotations anchored with W3C Web Annotation selectors: stable-unit-ID + `TextQuoteSelector` (prefix/suffix) + `TextPositionSelector` fallback; rebase failure → orphan tray. Re-anchoring/orphan transitions are themselves recorded events (deterministic).

**D5 — web↔daemon: server-authoritative state, daemon = outbound capability worker.** No `bash $STRING` on the wire — only typed capability-id + structured args against a server-known capability manifest (daemon holds the local allowlist + sandbox). WebSocket + versioned envelope (`schema_version`, version negotiation); at-least-once → command-id idempotent execution. Per-device credential (per-machine revoke); OIDC/OAuth2 for the browser. Self-hosted = same architecture run locally.

**D6 — Round-open config pin.** Threshold, vote budget, weight `formula_version`, and `blast_radius_formula_version` are pinned in the `RoundOpened` event (full config snapshot or content-hash); changes take effect next round. Replay reads config from the log, never live settings.

**D7 — Tamper-evidence: hash-chain PLUS signed checkpoints + external anchoring (v1, not deferred).** Hash-chain (`hash = H(prev_hash ‖ canonical(payload))`) catches accidental corruption; **signed checkpoints + periodic external anchoring** (published where we cannot edit) defeat malicious insider re-chaining. Verification is on raw bytes. Requires key custody (HSM/KMS) + signing cadence — see D15. _(Winston changed his vote from "defer signing" to "v1 required" under the long-term-correctness rule.)_

**D8 — Epistemic status first-class, recorded as transition history.** Status enum {`verified-by-human`, `actively-approved`, `lazy-passed(opportunity-exhausted)`, `machine-asserted(verifiability-floor)`}, event-sourced state machine (cannot be set directly; upgrade requires the corresponding human-action event). Recorded as the *transition history*, not just the current value. **Invariant: silence never counts as yes-weight; never fabricate certainty into the immutable record.**

**D9 — Lazy-consensus redesign (revises PRD FR-18).** Trigger = **positive quorum (actively-approved > 0) + opportunity exhaustion**, with the 2h wall-clock demoted to a **backstop**. Opportunity exhaustion is a **per-member** predicate (AND across affected members): `NotificationDelivered` (delivery-confirmed, not send-attempted) ∧ active-window elapsed. Timer-fire is itself an event; `seq(dispute) < seq(timer)` cancels the lazy approval (ledger sequence, not wall-clock). **If delivery is unconfirmed when the backstop fires, the result is `deferred`/human-escalation — NOT `lazy-passed`.** _(Winston changed his vote from "timer-primary" under the long-term-correctness rule.)_

**D10 — Grounding: verifiability floor + human lifecycle trust + decay (resolves PRD Open Q8).** Two-tier: (1) machine **verifiability floor** — cited source is resolvable and actually contains the claim (checkability, not citation count); (2) human **lifecycle trust** — verify/deprecate. Required grounding strength = **f(blast radius)** (pinned formula, reusing the clarification-stage blast-radius computation). **Trust is a stock with outflow**: it decays on staleness/contradiction/link-rot — *stale certainty is fabricated certainty*. Verifiability results are themselves facts with their own epistemic status; re-verification is a new event.

**D11 — Deterministic numerics.** Consensus math uses fixed-point integer micro-units or rationals (NO float; type-level deny in the consensus crate). Explicit scale + deterministic rounding/tie-break (e.g., banker's). Weight components recorded at `VoteCast` time. Float drift would break cross-platform replay (D3).

**D12 — Vote integrity.** Every `VoteCast` stamped with `round_id` + client idempotency `vote_id`, plus a `(member, round)` uniqueness constraint (idempotency-key alone is insufficient against double-vote). Denominator defined explicitly and derived deterministically from the ledger at fold time: pre-close = active votes; post-close = active + lazy-passed. Machine-asserted/unverified status never inflates yes-weight (links to D8).

**D13 — Event schema versioning + deterministic upcasting + reducer_version (NEW; top-priority blocker).** Every event carries `schema_version`; evolution is via pure read-time upcaster chains (no in-place migration). `reducer_version` is recorded so multi-year replay is reproducible. CI gate: a frozen historical log fixture must replay byte-identical (or via tested upcasters) on every reducer change; mutation-test the upcasters. _Without this, D1/D3/D6 determinism silently rots into false-green. Unanimous (Winston/Amelia/Murat)._

**D14 — Erasure vs immutability: crypto-shredding (NEW).** Reconcile append-only immutability with GDPR right-to-erasure via per-subject encryption keys (key deletion = tombstone). Retrieved context (D2) may carry secrets → redaction before freeze + encryption at rest. Legal + long-term correctness; cannot be retrofitted.

**D15 — Actor identity, authority, agency provenance + key lifecycle (NEW).** Every weight-bearing action is attributed to an identity class {`human`, `agent-on-behalf-of-human`, `autonomous-machine`}; **epistemic status (D8) is derived from agency class, not the channel** — closing the laundering path where a daemon capability worker (D5) could turn machine-asserted into human-approved. Includes key rotation/revocation (D5 per-device, D7 signing) and member-uniqueness continuity (D12).

**D16 — Epistemic Conservation invariant (system law).** For every fact in the record, *asserted epistemic weight ≤ actually-supplied human-judgment weight.* The system may **lose** certainty (decay/dispute) but may never **manufacture** it; the human-judgment contribution of silence, elapsed time, citation count, machine assertion, and numeric thresholds is exactly **0**. An auditable quantitative law (D11/D12 keep the accounting honest), not just a prohibition.

**D17 — Epistemic-debt feedback gate (NEW; Dr. Quinn's thermostat).** A fact whose epistemic status (D8) is below the floor its blast radius requires (D10) **cannot be consumed as a premise for downstream decisions without explicit human promotion**. This turns the D8 dashboard into a control loop — blocking under-grounded facts from fossilizing as load-bearing premises.

**Top residual risks after this ledger** (Murat): (1) reducer/event-schema version drift → mitigated by D13 + golden-master replay CI; (2) LLM replay-by-re-invocation regression → mitigate by forbidding network capability on the replay path (panic-mock outbound, assert zero calls); (3) lazy-approval vs mid-dispute under uncertain delivery (race "B") → delivery-confirmed receipts + chaos test (drop/delay receipts → never auto-approve without confirmed opportunity).

**PRD reconciliation:** D9 **revises PRD FR-18** (lazy consensus is no longer pure 2h wall-clock; 2h becomes a backstop). PRD Open Q5 (web↔daemon transport/auth) resolved by D5. PRD Open Q8 (grounding sufficiency) resolved by D10. PRD Open Q9 (lazy-consensus vs timezones) resolved by D9. These will be back-propagated to the PRD on the next PRD update pass.

**Paradigm note (Dr. Quinn, leverage level 3):** the deepest decision is the goal shift from *"procedure complete = legitimate"* to *"legitimacy = responsible human judgment proportional to blast radius; the system's job is to protect and record judgment, not simulate it."* D8/D16/D17 operationalize this.

## Starter Template Evaluation

### Technical preferences (user-confirmed)

- **Core engine + local daemon language: Rust** — best fit for the decision ledger: reducer purity (D3), fixed-point/rational determinism + cross-platform byte-identical replay (D11), single-binary daemon (D5), append-only ledger on Postgres (D1), and signing (D7). Matches the builder's existing Rust expertise.
- **Web UI: Dioxus (Rust full-stack)** — fullstack Rust web framework (fine-grained reactivity via signals, SSR + hydration, server functions, multi-platform target) on **Axum**. One language across the entire stack; the same codebase can target web, desktop, and mobile.
- **Starter posture: official full-stack starter (not a heavyweight opinionated mega-starter, not bare-from-zero).** Use a Dioxus fullstack project (`dx new` or manual scaffold) as the web/server foundation inside a Cargo workspace, then add the core-engine and daemon crates. Aligns with Winston's boring-tech preference and avoids the eject/removal cost of a JS mega-starter (T3/Redwood/Blitz are React/Node and incompatible with a Dioxus+Rust stack anyway).

### Primary technology domain

Full-stack Rust: a Dioxus+Axum web/server application + a separate Rust daemon binary + a shared core-domain crate, all in one Cargo workspace.

### Verified current versions (web-researched, June 2026)

- **Rust** 1.96.0 stable.
- **Dioxus** 0.7.x stable (0.7.9; unified crate includes router, meta/head, SSR, server functions, Axum integration). 0.8.0-alpha.0 (2026-05) is the next major in progress — **pin to the 0.7 stable series for v1.**
- **`dx` CLI** — official build tool (`dx serve`, `dx build`); hot-reload RSX, integrated Tailwind auto-detection, asset pipeline with `asset!()` macro.
- **Axum** 0.8.x (Tokio-native HTTP + WebSocket) — used by Dioxus SSR; also hosts the multiplayer WS hub (NFR-1).
- **tokio** 1.51.x LTS.
- **PostgreSQL** 18 (generated columns, `uuidv7()` time-ordered IDs, RLS for ACL inheritance, logical decoding) — append-only ledger store (D1).
- **sqlx** (raw, compile-time-checked queries; preferred over an ORM for an append-only ledger).
- **rust_decimal** (128-bit fixed-precision, `dec!` macro) for deterministic consensus math (D11); `fastnum` as alternative for larger ranges.
- **ed25519-dalek** 2.2.0 for signed checkpoints (D7).
- **genai** / `rig` for multi-provider LLM routing (cheap-acquisition / frontier-digestion, FR-28) — avoids rolling our own provider abstraction.
- **Sigstore Rekor v2** (GA, Trillian-Tessera tile-backed) — reusable external transparency log for periodic checkpoint anchoring (D7), instead of building our own Merkle log.

### Selected foundation: Dioxus fullstack on Axum, in a Cargo workspace

**Rationale.** A single-language full-stack lets the **event/fact types, reducer inputs, epistemic-status enum (D8), Change Proposal / Variant DTOs, and schema versions (D13)** live in one shared crate consumed by server, browser (WASM), and daemon — eliminating cross-tier schema drift by construction. Dioxus SSR runs on Axum, so the server-authoritative backend (D5) and the web framework are the same process; Axum WebSockets carry presence + comment fan-out (NFR-1). The pure reducer, hash-chain, and fixed-point math (D1/D3/D11) live in the shared/server core crate — never in the browser — so WASM renders projections only, preserving the replay determinism contract. Dioxus additionally provides a **multi-platform target** (web, desktop, mobile from one codebase), which preserves the option for a native desktop app alongside the daemon without a separate UI stack.

**Proposed workspace layout (first implementation story = scaffold this):**

```
ideapot/                      # Cargo workspace
├── crates/
│   ├── core/                 # shared domain: events/facts, reducer (pure, D3),
│   │                         #   epistemic status (D8), DTOs, schema_version + upcasters (D13),
│   │                         #   fixed-point consensus math (D11). no_std-friendly where possible.
│   ├── ledger/               # append-only store on Postgres (sqlx), hash-chain + checkpoints (D1/D7)
│   ├── server/               # Dioxus SSR app + Axum: server fns, WS hub, OIDC, projections (D5)
│   ├── web/                  # Dioxus client (WASM) — UI projection only (signals)
│   └── daemon/               # outbound capability worker: git/URL/bash acquisition,
│                             #   LLM routing via genai (FR-28), per-device cred (D5)
├── Cargo.toml                # workspace
└── Dioxus.toml               # dx CLI config for the fullstack server+web build
```

**Initialization command (first implementation story):**

```bash
# scaffold the Dioxus+Axum fullstack app, then restructure into the workspace above
cargo install dioxus-cli
dx new ideapot                                # fullstack template with router + Tailwind
# then: lift into a workspace and add core/, ledger/, daemon/ crates
```

**Architectural decisions provided / implied by this foundation:**
- **Language & runtime:** Rust 1.96; tokio async; WASM (browser) + native (server, daemon).
- **Web/SSR:** Dioxus 0.7.x + Axum; server functions as typed RPC; signals for reactive projection rendering; type-safe enum-based routing.
- **Styling:** **Tailwind CSS + DESIGN.md design tokens + hand-built components** (resolved by the `bmad-ux` pass, 2026-06-21 — supersedes the prior `[ASSUMPTION: Tailwind]`). Tailwind utility classes with Dioxus `dx` CLI auto-detection; the DESIGN.md tokens are the source of truth; **DaisyUI (and any heavyweight component library) is rejected** — its opinionated look would fight the bespoke editorial identity, so diff views, comment threads, the DAG canvas, and vote tokens are hand-built. Light/dark are token-driven. Fonts = **system-font stacks** (system serif for the document hero, `system-ui` for chrome, mono for code) with a **self-host webfont seam** to swap in licensed webfonts later without restructuring.
- **Data:** PostgreSQL 18 + sqlx (raw, compile-time-checked); append-only ledger + projection tables in one transaction (D1).
- **Determinism:** `rust_decimal` fixed-point in the core crate; float denied in the consensus path (D11).
- **Code organization:** Cargo workspace with a shared `core` crate as the single source of domain types (D13).
- **Testing:** `cargo test` + property tests (replay-equivalence, cross-platform hash) — detailed in the validation step.

**Note:** Project initialization (scaffold + workspace restructure) should be the first implementation story.

**Open trade-off (recorded):** Dioxus has a smaller collaboration-UI component ecosystem than React; some rich-diff / comment-thread widgets will be hand-built. Accepted because IdeaPot has no free-text co-edit (D4) and the full-stack type-sharing + multi-platform benefit outweighs it. `[ASSUMPTION: revisit only if UI widget cost proves higher than expected.]`

## Core Architectural Decisions

_Step 4 extends the D1–D17 ledger with concrete, buildable decisions (D18–D34) on the Rust/Dioxus foundation, under three cross-cutting design disciplines the user mandated — **SOLID, Hexagonal (Ports & Adapters), Functional Programming** — and two adversarial party-mode rounds (Winston, Amelia, Murat, Dr. Quinn, Mary), ratified under the standing rule: **choose per spec and long-term correctness over MVP-shortcut convenience.** The deepest result of round 2 is the concretization of D33 (Kernel/Constitution separation) into a buildable, capture-resistant, deterministically-replayable mechanism — the single highest-leverage decision in the architecture._

### Decision Priority Analysis

**Critical (block implementation):** D18 (execution topology), D30 (functional core / imperative shell), D31 (hexagonal structure), D33 + D33.a–g (Kernel/Constitution separation), D34 (Decider + Process Manager).

**Important (shape architecture):** D19–D29 (data, async work, auth, protocol, frontend, infra, observability), D32 (anti-vacuous conformance), Port-Signature Discipline, no-implicit-owner constraint.

**Deferred (post-MVP, seam preserved):** Constitution Guardian governance/authority layer (D33.f); daemon-side digestion (D18) until a concrete data-residency/local-model driver appears; multi-node presence fan-out (D21); OTel export (D28). Each defers the *process/scale* layer only — the *event types, ports, and interpreter seams* ship in v1 so later activation is purely additive.

### Execution Topology, Functional Core & Effect Model

**D18 — Execution topology: the LLM call is a port; orchestration is server-authoritative (thin-worker).** `ModelPort` (redacted envelope in → utterance out) is a genuine, substitutable seam (in-process server **or** queue-pulling daemon). The **orchestrator is NOT location-agnostic** (it must read ledger projections to assemble context) — so orchestration + context assembly + **D14 redaction run server-side (application layer)**, and emit a `LlmCallRequested { redacted_envelope }` event. The daemon is a **thin capability worker**: pull from the queue, call the provider with the **given bytes verbatim**, return `LlmUtteranceProduced`. The daemon never reads the ledger, holds no document state, and needs no DB credential — preserving D5 server-authoritative. Daemon-side digestion (fat-daemon Topology B) is **rejected for v1** and built only when a concrete driver (on-prem data residency, local large model, GPU box) appears. _Acquisition (cheap, local tools) always runs daemon-side; only digestion's execution site is at issue._

**D30 — Functional Core / Imperative Shell (the "Decider" pattern; extends D3).** Two pure functions express the domain:
- `decide(state, command) -> Result<Vec<Event>, DomainError>` — pure decision function; returns events only, performs no I/O.
- `evolve(state, event)` — the D3 reducer (fold).

Disciplines:
- **Effects at the edge.** All I/O (LLM, clock, RNG, persistence) is gathered by the imperative shell (application layer) via ports *first*; the pure `decide` is then called with all data in hand; the returned events are persisted by the shell.
- **`evolve` signature is `fn evolve(state: &mut State, event: &Event)`** — *contractually pure* (no I/O, deterministic, same inputs → same state) with mutation as an implementation detail. **Event-log immutability is a sacred correctness invariant (append-only, never mutated in place); in-memory fold-accumulator immutability is merely a performance choice.** A literal immutable-return `evolve` would make replay O(n²); the `&mut` accumulator removes that while preserving determinism and byte-identical golden-master replay.
- **Errors as values.** The domain returns `Result<T, DomainError>` only — no panics, no `anyhow` leaking inward. Adapter errors (`sqlx::Error`, provider errors) are mapped to domain errors at the application boundary.
- **Make-illegal-states-unrepresentable, scoped to audit risk.** Applied aggressively only to trust-critical state machines (epistemic status, proposal lifecycle, anchoring status, capability token); the long tail uses parse-don't-validate (validated newtypes with `Result`-returning smart constructors). See D33 for the substrate/policy split that governs *which* illegal states may be type-encoded.
- **Certainty as an ASYMMETRIC type-state.** Encode epistemic certainty as a direction, not a level: `Witnessed<T, Judgment>` — *manufacture* is unrepresentable (no constructor exists without a human-judgment witness), *loss* is an always-legal free transition. This makes D16 (Epistemic Conservation: the system may lose certainty but never manufacture it) a **type law**, not a runtime check (same idiom as the `Secret<T>` newtype). Avoids the symmetric-`Verified<T>` trap where modelling loss is ugly and therefore omitted (silent manufacture by omission).
- **Epistemic status is a fold-derived projection, never a stored/deserialized column.** Domain enums carry **no `sqlx`/`serde` derives**; the only path to `Approved` is `evolve` applying an `ApprovalGranted` event. Read models use separate query DTOs and are never reconstructed into the authoritative enum (which would let any row forge a status). Snapshots are server-authored + integrity-signed and validated by the golden-master `snapshot == full-replay` byte-identity gate (trusted because *verified*, not because serde is safe).
- **No `tracing`/logging in the domain crate** — replaced by deliverables, not an assumption: (1) rich typed domain errors carrying context (`InvariantViolated { seq, field, expected, got }`); (2) a deterministic **replay-diff utility** that returns the first divergence point as a value, with a positive-control CI test (corrupt a golden master → util pinpoints the exact `seq`); (3) shell-level per-`seq`/latency tracing. With these, debugging a pure deterministic core is *easier* than a traced impure system.
- **Redaction is a deterministic pure transform in the application layer, run before append.** Raw secrets **never enter any event** (immutable + GDPR-erasure conflict — D14). The redaction salt comes via the RNG port and is recorded as an event, preserving byte-identical replay. _Open item: utterance **egress** policy — a model may parrot a secret into the immutable ledger; ingress redaction is one-directional only._
- **Async ports use `async-trait`** (dyn-compatible for mocks + conformance suites); the "async sandwich" rule holds: never hold `&state` across an `.await` (`decide`/`evolve` are sync, so the rule is structural).

**D34 — Decider + Process Manager (`react`).** The Decider pair alone does not cover asynchronous effects (a pure `decide` cannot call an LLM). A **process manager** `react(event) -> Vec<Command>` models effectful flows as explicit multi-step sagas, e.g. the LLM call:
```
cmd → decide → [LlmCallRequested] → shell: ModelPort.complete().await
    → cmd' = LlmCallReturned(utterance) → decide → [UtteranceRecorded]
```
This is a first-class design element (budgeted now, not discovered mid-implementation). Effect-as-event ordering — port result recorded as an event *before* the fold consumes it — is the runtime form of the D3 reducer-purity keystone.

### Hexagonal Structure & SOLID Discipline

**D31 — Hexagonal (Ports & Adapters) + dependency rule (DIP), decoupled from crate count.** Dependencies point inward only: `domain ← application(ports) ← adapters/drivers`. The domain crate has zero internal dependencies; port traits are owned by `application`; adapters implement them; composition roots (`server`, `daemon` binaries) inject concrete adapters. Enforced by a module-boundary lint (extends D3): the domain crate forbids `std::time`/`fs`/`rand`/net imports and any I/O dependency; adapter→adapter dependencies are forbidden.

**Port inventory (ISP — narrow, no fat "infrastructure port"):** `ModelPort` (D18), `AcquisitionPort` (daemon-side; bash/URL/git **+ filesystem source**, D40), `LedgerWriterPort` / `LedgerReaderPort` (read/write split), `JobQueuePort` (D19), `KeyStorePort` (D24 — signing/shred keys **+ provider API keys + git PATs**, D39), `PresenceBusPort` (D21), `AnchoringPort` (Rekor, D7), `ClockPort` / `RngPort` / `IdPort` (D3 determinism), `NotificationPort` (D9 delivery), `AuthorizationPort` (D22), `CapabilityExecutorPort` (the daemon is a driven adapter from the server's view), `CapabilitySandboxPort` (D47/D48 — **daemon-internal** OS-confinement wrapping the actual capability execution that `CapabilityExecutorPort` exposes to the server; bwrap/seccomp/Landlock; **the one genuinely new built port** of the 2026-06-22 library-adoption fold), `ContentRenderPort` (D35 — markdown/diagram → sanitized HTML/SVG), `HealthProbePort` (D39 — non-billable connectivity/init checks), `McpClientPort` (D41 — MCP host/client; **invocation deferred, seam only**) + a `SkillRegistry` (D41, config-fact-backed), `PresencePort` (D45 — ephemeral presence/cursor store, in-memory local / UNLOGGED or transient-NOTIFY hosted), `ChangeFeedPort` (D45 — Postgres `LISTEN/NOTIFY` change feed + scripted test-double), `DeliveryFaultPort` (D45 — drop/delay/reorder fault injection for real-time tests). The `ContentBuffer` (D46 — ephemeral block buffer → snapshot fact at commit) is a CRDT-ready seam, not a fat infrastructure port. `EgressProxyPort` (D47/ADR-A) is a **v2 seam note only — NOT a built port in v1**: app-level typed-capability gating is the v1 D5 outbound boundary, and the network-level egress proxy (rama, alpha) is deferred to v2 as additive defense-in-depth behind this seam.

**Crate count is a SEPARATE decision from port count.** Party-mode consensus (Winston/Amelia/Dr. Quinn): start at **~5–6 crates**, not ~10. A crate boundary earns its keep only when it (a) isolates a heavy/optional dependency subtree from the inner build loop, or (b) is a deployment artifact. Everything else starts as a module and is promoted on the Rule of Three (concrete-first — splitting before the domain teaches the real fault lines freezes a *current* belief into a wall, which is the module-level form of the D33 policy-in-types error).

```
ideapot/ (Cargo workspace)
└ crates/
  ├ domain/        # pure: types, events, decide(), evolve(&mut), consensus math (rust_decimal),
  │                #   epistemic FSM, constitution interpreter. NO sqlx/serde/tracing/tokio/async deps.
  ├ application/   # ports (traits) + use-case services + process managers (imperative shell).
  │                #   conformance test-kit behind a `testkit` feature (or a ports-testkit crate) to avoid cycles.
  ├ adapters/      # ONE feature-gated crate to start: features = postgres, llm, keystore, presence,
  │                #   anchoring, acquisition. postgres/llm/anchoring are first graduation candidates
  │                #   (heavy/optional deps); split out on proven pressure.
  ├ server/        # DRIVING adapter: Dioxus SSR + Axum (HTTP/WS), composition root #1
  ├ web/           # DRIVING adapter: Dioxus WASM UI; features = server/web split (non-negotiable)
  └ daemon/        # composition root #2: in-boundary driven adapters + dial-out to server
```
Build hygiene (Amelia): orphan-rule cost is real — domain types get **no foreign-trait derives**; adapters define `PgEventRow` etc. with `TryFrom<PgRow> for domain::Event`. `sqlx` offline mode (`SQLX_OFFLINE` + checked-in `.sqlx`) is mandatory for CI determinism. `async-trait` is the agreed dyn-dispatch mechanism (D30).

**D32 — Anti-vacuous conformance (LSP enforcement).** One reusable conformance suite per port, run against every adapter. "Same suite against real + mock" is **vacuous by default** — it proves the contract was followed, not that the contract captured real semantics. Anti-vacuous controls (Murat):
- **Required adversarial scenarios** in the contract (e.g. `JobQueuePort`: two concurrent claimers, exactly one wins). If a mock cannot express a required scenario, it is **DISQUALIFIED** (its inability signals a leaking abstraction), not passed.
- **Mutation-test the conformance suite itself** (inject a contract-violating mutant adapter; if the suite stays green it is vacuous). Keystone meta-gate.
- **A third adapter is mandatory for stateful ports: a cassette/fault adapter** (recorded real provider 429 / mid-stream disconnect / truncation / malformed tool-call transcripts via a VCR mechanism).
- **Mocks are tagged "narrowed-contract."** Using a narrowed mock where the full contract is required makes the harness **FAIL** (kills false LSP confidence on un-mockable properties like Postgres SSI or provider failure modes).

### Kernel / Constitution Separation (the #1 architectural boundary)

**D33 — Kernel interprets the constitution; it never embodies it.** Split "illegal states" into two kinds:
- **SUBSTRATE invariants** (mechanical, timeless): provenance-less facts, manufactured epistemic weight, history mutation. Encoded in Rust types — the kernel.
- **POLICY invariants** (temporal: consensus threshold, who-must-approve / relevance-expertise weighting, vote budget, lazy-consensus params, grounding-strength = f(blast radius), epistemic-debt promotion). These are **constitution-as-DATA**, runtime-interpreted, versioned, and produced/amended *through the same convergence engine* the team uses for documents (the constitution is "just another converged document" — meta-converged, never hand-written by an authority).

Encoding policy in types would freeze the constitution in the compiler and **invert governance leverage** (rule-changing power moves from inside the system to the codebase — the authoritarianism the product thesis rejects). The audit boundary is **SHAPE vs PARAMETER**:
- **SHAPE = code:** a closed `#[serde(tag="kind")]` tagged enum per formula (`WeightFormula::LinearV1 { w_evidence, w_intensity, w_relevance, w_expertise }`, `GroundingFormula::StepV1`, `ApprovalPolicy` as a closed selector enum). Append-only, evolved by PR + `reducer_version` bump. **No evaluator — interpretation is a `match`.**
- **PARAMETER = data:** `Decimal` coefficients, freely meta-converged.
- Rule: *data may only substitute numbers into a known closed form; anything needing branching / loops / composition / user-authored arithmetic is a new coded SHAPE, never data.* No DSL — "if there is no evaluator, there is no evaluator to audit."

**D33.a — Substrate fixed point (F1–F5): protect PROCEDURE, never CONTENT.** The strange loop (the rule that governs amending the rule) terminates by falling *down* to the substrate metalanguage (Tarski), not by stacking meta-meta rules up. The irreducible, content-free invariants the team can never converge away:
- **F1** append-only ledger (identity across time — the referent "self" points to).
- **F2** pure `decide`/`evolve` + deterministic replay (the metalanguage is itself fixed and reproducible).
- **F3** every amendment event carries a `parent_constitution_hash` (lineage is non-forgeable — D16 self-applied).
- **F4** the D6 round-open pin applies to the constitution itself: round N ratifies N+1, never retroactively N; an amendment cannot ratify itself.
- **F5** the substrate RECORDS but never EVALUATES merit (it cannot manufacture a "yes").

Protecting *content* in types re-imports authoritarianism; protecting *procedure* in types is legitimacy. **The ultimate amendment of last resort is EXIT / FORK-WITH-PROVENANCE:** because the ledger is copyable and replay is deterministic, any fork is verifiable; the kernel mechanically rejects any amendment that would make the ledger non-copyable / non-replayable. _founder posits, the team disposes — by staying or forking._ A small set of **structural admissibility constraints** (rank/title/seniority is never an *input* to weight; no AI-proxy decides; universal symmetric proposal+vote rights; audit-log immutability) is enforced by the substrate admissibility validator (an amendment violating them is *malformed* → rejected pre-ratification) — these constrain *what may be an input/procedure*, not *what outcome is correct*, and the fork valve remains the final backstop.

**D33.b — Deterministic constitution interpreter + replay honesty.** `interpret(policy_slice, ctx) -> PolicyOutcome` is a total function in the pure core. Because behaviour is now data, `decision = f(constitution_bytes, interpreter_version, policy_inputs, fold_inputs)` — **all four** enter the replay fingerprint:
- `RoundOpened` (extends D6) embeds a **self-contained `PolicySlice`** that the reducer math reads *exclusively*; the `constitution_version` content-hash is recorded as **provenance metadata only** (not read by the math), so there is exactly one source of truth for the computation. Slice-extraction correctness is a write-time CI check, not re-verified at replay.
- **`interpreter_version` is pinned** (the constitution is a small language; same bytes + different interpreter rounding/precedence ⇒ different decision; `reducer_version` covers the fold, not the policy-eval surface).
- Constitution bytes live in a content-addressed store; **a CAS miss panics — never fall back to current** (silent drift).
- **Keystone self-check:** replaying from genesis independently re-folds the constitution; `folded_hash == pinned_hash` or the round is **poison → halt**. This turns "policy is data" from a liability into a verifiable invariant, reusing the D13 replay gate for free. Snapshot/partial-replay paths embed the materialized constitution and apply the same cross-check.
- **Policy-formula INPUTS are event-sourced** (e.g. `blast_radius` is frozen at decision time, never recomputed from live state) — the most common replay leak.
- Constitution data is **decimal-only** (no float), with canonical deterministic (de)serialization included in the golden master; `constitution_version` = blake3/sha256 over canonical bytes.
- **Three orthogonal version axes, not multiplicative:** `reducer_version` (code; golden master keyed to this axis only, monotonic), `constitution_version` (data; declares `min_reducer_version`), `schema_version` (payload; read-time upcasters, D13). Composition invariant: formula registry append-only + `reducer_version` monotonic + constitution declares `min_reducer_version` ⇒ replay needs only `code_version ≥ min_reducer_version` (a subset check, not a cross-product).
- The interpreter is **total and bounded (non-Turing-complete)** — this is the single most important cut; a Turing-complete policy language makes admissibility validation the halting problem (undecidable).

**D33.c — Amendment mechanism = low-pass dwell filter (resolves the adaptable-vs-capture-resistant contradiction via TRIZ separation-in-time).** Supermajority-as-primitive is rejected (a single-moment snapshot poll relocates capture to whoever controls turnout/timing). Instead: **adaptability = a high-frequency channel** (anyone proposes cheaply, zero friction); **stability = a low-pass filter** — committing to the constitution requires *dwell / persistence across multiple independent rounds under composition-churn* (the participant set changes between rounds). Factional capture is high-frequency noise (sudden, timed, transient); genuine convergence is a low-frequency signal (sustained). Dwell intensity = a **deterministic function of blast radius** (graph reachability over the rule-dependency graph — touching the rules the amendment procedure itself depends on = max radius = max dwell), self-similar with the core thesis *legitimacy ∝ blast radius*, computable without a referee. **The system never "detects capture" (impossible — would violate D16); it measures whether support is an attractor (stable under perturbation) vs a manufactured fixed point (collapses under churn),** and records only "this passed the filter."

**D33.d — Doom-loop governor.** A self-modifying rule system fails two ways: **self-loosening ratchet / governance autophagy** (the constitution lowers its own future amendment bar → reinforcing loop → instantly capturable) and **self-tightening lock** (bar → ∞, evolution frozen). Governors bound the *rate* without freezing: an **anti-autophagy pawl** — any amendment that *lowers* amendment difficulty is auto-classified max-blast-radius **and measured under the pre-amendment (stricter) parameters** (F4 round-open pin), so loosening cannot bootstrap itself; plus a **floor invariant** — the kernel rejects any amendment that makes the constitution unamendable/unreachable ("you cannot converge away the ability to converge"). The strange-loop fixed point (D33.a) and this governor are the same structure from two angles.

**D33.e — Tiered + directionally-asymmetric entrenchment.** Friction is asymmetric not only per-parameter but **per-direction**: *strengthening* an anti-capture invariant must be easier than *weakening* it. The engine classifies each amendment strengthen / weaken / neutral against the entrenched definitions; each parameter carries a **signed "protectiveness" direction in its type**; a contested classification **defaults to the higher friction class** (fail-safe toward entrenchment).
- **Tier 0 — Entrenched (eternity clauses):** the rank≠weight-input principle, the amendment rule itself (meta-meta), no-delegation/no-AI-proxy, provenance/transparency + audit-log immutability, universal symmetric proposal/vote rights. Friction: effectively un-amendable (change = fork) or near-unanimity + longest window + cooldown + a **self-referential guard** (an invariant-weakening amendment is evaluated under its *own currently-in-force version* at proposal-open — blocks bootstrapping a weaker rule then using it immediately).
- **Tier 1 — High-friction (structural-but-tunable):** consensus thresholds, who-must-approve set, weight *numbers*, quorum floors, vote budgets, lazy-consensus scope. Friction: affected-weighted supermajority + full window + lazy-consensus OFF + cooldown + single-subject atomicity + status-quo-on-ballot.
- **Tier 2 — Free-tune (operational):** doc-level lazy timers, notification cadence, UI defaults, non-invariant grounding format, label taxonomy, low-risk epistemic-debt thresholds. Friction: normal convergence.

Capture-vector defenses (structural, not policy): minimum deliberation window (entrenched floor) + async-default + eligible-set snapshot frozen at proposal-open + quorum-of-the-affected (timing); **lazy-consensus disabled for constitutional amendments** + affirmative quorum + fail-closed-by-timeout (turnout/attention — *documents may pass by lazy-consensus, the rules governing lazy-consensus never may*); universal/symmetric proposal right + status-quo always on ballot + auto counter-proposal slot (agenda-setting); **type-enforced single-subject atomicity** with per-parameter line-item tally and engine rejection of bundled heterogeneous-class amendments (bundling/logrolling); re-proposal cooldown/hysteresis + vote budget applied to *proposals* + **burden of proof on invariant-weakening** (a re-proposal without new evidence is auto-rejected as unpaid epistemic-debt — "repetition without evidence is structurally inert," disarming the named "verbose-fool gaslighting" threat). A **static admissibility validator** (substrate, pre-ratification: threshold ∈ (0, electorate], every formula total over its declared input domain, quorum reachable) plus a **liveness-after-amendment** property guarantee the engine cannot be bricked.

**D33.f — Bootstrap legitimacy: constitution-0 is honestly illegitimate (`git init`).** Legitimacy is a property of trajectory, not origin. constitution-0 ships as a **labeled public default** (provenance: "written by installer, never ratified"; visibly distinct from team-ratified) with epistemic status **`FOUNDER-POSITED, UNRATIFIED, blast-radius=total`** (D8 — not laundered). The system runs in **provisional mode** (low-risk only, outputs marked provisional) until a **mandatory first-ratification meta-convergence**; the installer cannot flip to authoritative mode by their own authority, and chooses from verified versioned public templates. **No persistent installer/admin/owner privilege, and no single-identity escape hatch / emergency override around constitution convergence** (the most reliable single capture vector); if an emergency mechanism is ever required it must be time-boxed + auto-reverting + loudly logged + post-hoc-ratified, never standing power. Descent is verified by a `parent_constitution_hash` chain walked from the trusted, signed, Rekor-anchored `ConstitutionGenesis` event (fork detection on a contested parent).

**D33.g — Anti-capture telemetry (transparency-as-defense, applied recursively to the constitution).** Capture that cannot be prevented is made undeniable in the record. First-class, member-visible (no privileged observer), append-only, itself entrenched: full amendment provenance (proposer/diff/class/direction/rule-version); per-amendment turnout (eligible snapshot, voters/abstain/absent); deliberation timeline (actual vs minimum window → speed-run flag); re-proposal lineage (attrition pattern); a dissent ledger (resolved-by-evidence vs out-waited); **power-correlation telemetry — the primary anti-capture metric: record each position's evidence-grounding score *and* the holder's rank; high-rank positions winning at a rate decoupled from grounding score is the capture signature**, made measurable/alarmable; concentration metrics (Gini-like over proposal authorship / agenda-setting / decisive votes); drift-from-default trajectory (boiling-frog monotone erosion); reversibility receipts. Threshold breaches auto-raise an epistemic-debt flag.

**v1 cut (D33):** the pure interpreter, the SHAPE enums (even single-variant — the enum's existence is the seam), `RoundOpened.policy_slice`, and real Rekor-anchored `ConstitutionGenesis`/`ConstitutionAmended` events ship in v1. The invariant **"all constitution state change is a `ConstitutionAmended` event"** holds from day one even without the Constitution Guardian; meta-convergence later becomes simply *another producer* of that event (zero kernel/interpreter/schema change). Only the governance/authority process layer is deferred.

### Data, Async Work, Auth, Communication, Frontend, Infrastructure

- **D19 — Async agent work = `JobQueuePort` + Postgres `SELECT … FOR UPDATE SKIP LOCKED` adapter.** Clarification loop, batch convergence, refuter run as durable jobs (no new infra; crash-safe reclaim). The orchestrator depends on the port, not Postgres.
- **D20 — Projections are rebuildable, not migrated.** `sqlx` 0.9 migrations manage only the append-only `events` table + checkpoint tables (additive). A projection schema change = bump `reducer_version` (D13) + drop & rebuild from the ledger (the D1 drop→rebuild→byte-identical gate enforces it). Projection evolution is a code change, not an ops migration.
- **D21 — Ephemeral presence lives outside the ledger, behind `PresenceBusPort`.** Cursors/typing/online-status are not facts (D8/D16: zero judgment weight). v1: in-memory in the Axum WS hub (single node); a Redis / Postgres-LISTEN-NOTIFY backend is an additive multi-node option.
- **D22 — Authorization = `AuthorizationPort` (app-layer) from recorded ACL-snapshot facts, with Postgres RLS as defense-in-depth.** The source-inherited grant (git/wiki) resolved at access time is recorded as an auditable, replayable fact; ACL resolution is an adapter. RLS backstops the commercial multi-tenant deployment.
- **D23 — Identity = BYO-OIDC, with a recommended companion IdP (Authelia/Keycloak via compose) for OSS self-host; no in-process IdP.** Per-device daemon credentials are separate (D5); member continuity keyed to a stable subject id (D12/D15).
- **D24 — Key custody behind `KeyStorePort`** (OS-keyring / age-encrypted file for self-host; cloud KMS for commercial) for the D7 signing key and D14 per-subject shred keys, with rotation/revocation (D15).
- **D25 — Protocol.** Browser↔server: Dioxus **server functions** (typed RPC) + **SSE (down) + POST (up)** (live projection/presence stream, versioned envelope D5; **refined from WebSocket by D45, 2026-06-21 — the daemon↔server WebSocket dial-out below is UNCHANGED**). Daemon↔server: a persistent WebSocket with the same envelope, typed capability-id, at-least-once + command-id idempotency, **daemon dials out** (firewall-friendly self-host). Errors: `thiserror` domain errors → stable-coded envelope variants; no internal detail crosses the trust boundary.
- **D26 — Client rendering.** The browser renders projection deltas over **SSE** (Dioxus signals; refined from WS by D45). Comment creation may render **optimistically in the UI** (append-only, D4) then reconcile against the server-confirmed event (command-id). Document **body is never optimistic in the UI** (no client-side speculative body rendering) — it changes only via a **server-authoritative single-writer** write. **[Refined by D43/D46, 2026-06-21: in a `cold` region that write is a **direct** edit (no change-proposal ceremony) guarded by **optimistic-concurrency control** — expected-version → 409 + rebase (D46), which is server-side conflict *detection*, NOT optimistic UI; a `settled` region retains the change-proposal→vote path.]**
- **D27 — Packaging = single server binary + compose.** One server binary (Dioxus SSR + Axum + WS hub + Postgres job workers + orchestrator). Self-host: docker-compose (server + Postgres + recommended OIDC companion); daemons install on in-boundary machines. Commercial: same image on container orchestration + managed Postgres + KMS. **The self-host installer is not an authority** (see D33.f).
- **D28 — Observability & cost as facts.** `tracing` (stable) for structured logs/spans (shell only, never the domain — D30); OTel export feature-gated (crate not fully stable). LLM token/cost recorded as **ledger facts** beside the utterance (D2) → auditable, replayable, and driving FR-28 cost-aware routing. **Cost-ceiling extension (PRD FR-35):** the cost projection additionally feeds an optional **per-Round cost ceiling** (Session Config, pinned per Round via D6); when an open Round's projected cost crosses the ceiling the `session_director` **pauses convergence automation (D36) and raises an attention/epistemic-debt flag rather than fabricating a proposal or silently overspending** (NFR-5 trust > availability; D16). The ceiling reads the cost projection; it is never enforced by guessing.
- **D35 — Content rendering port & sanitization boundary (`ContentRenderPort`; satisfies PRD FR-34, added in the 2026-06-21 `bmad-ux` reconciliation).** A **single shared renderer** behind a driven port renders markdown → **sanitized HTML** and diagrams → **static SVG**, performed **server-side** (consistent with D5 server-authoritative): the WASM client hydrates already-sanitized output and **never renders untrusted markdown itself**. The same port serves the document body, **Change Proposals, Variants, and Comments**, guaranteeing consistent fidelity across all four surfaces (PRD FR-34); Comments are first-class rich-markdown objects authored against the same renderer. **Untrusted comment markdown and diagrams are sanitized at this boundary — no script execution, no active content reaches another Member.** Likely adapter shape: `pulldown-cmark` (markdown) + an HTML sanitizer (e.g. `ammonia`) + a server-side diagram→SVG step (mermaid-class) + syntax highlighting + a math (KaTeX-class) pass, living in a feature-gated `adapters/render` member, owned via the `ContentRenderPort` trait in `application/ports/` (D31 dependency rule, ISP-narrow per the D18/D31 port conventions) and reachable only from the `ssr` tree (Pattern 5 — it never enters the WASM build). Only DAG interactivity (pan/zoom/time-scrub) is client-side; rendering is not. Conformance (D32): a sanitizer mutant that lets a `<script>`/event-handler through must **FAIL** the suite — no vacuous green.

**D36 — Convergence-automation clock-freeze (pause/resume; satisfies PRD FR-36, added in the 2026-06-21 session-control reconciliation).** A Member pausing/resuming the session's time-driven advancement is recorded as append-only facts (`ConvergenceAutomationPaused { freeze_until_ms?, by, reason? }` / `ConvergenceAutomationResumed`). The **`session_director`** process manager (the minimal lifecycle driver, driven by the daemon round-tick scheduler) derives the current automation state from the ledger and, **while paused, emits no time-driven events** — no `TimerFired` for Lazy-Consensus opportunity exhaustion (D9) and no backstop `RoundClose`. Because opportunity exhaustion (D9) is gated on a `TimerFired` event the suppressed driver never emits, a frozen window cannot elapse into a lazy-pass — **silence during a freeze is never approval** (D16, self-consistent). Manual commands (vote, round open/close, apply) are unaffected: they are member-driven, not timer-driven. Auto-resume at `freeze_until_ms` is itself a driver-emitted event (a `ClockPort` decision crystallized as a fact, Pattern 3); default freeze 2h, pinned per Round like the other windows (D6). **Determinism (NFR-4) is preserved structurally:** every driver wall-clock decision already becomes an event, so pause only changes *which* `TimerFired`/`RoundClose` events the driver emits, and replay reads the emitted events — it never re-derives wall-clock (D3/D9/Pattern 3). The pause is a **session-lifecycle fact, not a constitution amendment** (it suspends the clock; it does not change a rule), so it lives in the deliberation/session stream, distinct from the `ConstitutionAmended` config-edit path (FR-35 rule edits *are* amendments; FR-36 pauses are not). Wired: `application/process/session_director`; facts via `migrations/0008_session_control.sql`.

**D37 — Session-scoped context-source allowlist (satisfies PRD FR-37, added in the 2026-06-21 session-control reconciliation).** The Input & Source Set is recorded as session-scoped configuration facts: the Artifact source reference + versions (FR-1/25) and an **allowlist** of context-acquisition sources (git/URL/bash-capability) the daemon may read. The allowlist **bounds `AcquisitionPort` dispatch at the application layer** and composes with — never widens — the server-known capability manifest (D5: the daemon's local allowlist + sandbox): an acquisition is admitted only if its source is in **both** the session allowlist **and** the capability manifest (**intersection, fail-closed**). Source-inherited ACL (D22/FR-26) is resolved and recorded per input and is **read-only** in IdeaPot (access is inherited, never redefined here). Set changes are append-only facts. Wired: membership is a `domain/access` rule, the manifest-intersection check is an `application` guard before `AcquisitionPort` dispatch; facts via `migrations/0008_session_control.sql`.

**D38 — Onboarding/Setup is infrastructure-only and authority-free (satisfies PRD FR-38, added in the 2026-06-21 onboarding reconciliation).** The first-run **Onboarding** wizard (a `server` surface + a `cli` equivalent), re-runnable as a **Setup & Health** view, initializes instance infrastructure and **confers no governance authority** — it creates no admin/owner role, and the operator who runs it gains no privilege over convergence or the constitution (D33.f, "the self-host installer is not an authority"; reinforces the no-implicit-owner constraint below). The split is strict: **non-secret configuration** (which providers/mounts/MCP servers are configured, tier assignments, mount paths) is recorded as **auditable instance-config facts** in the ledger; **secrets** (API keys, PATs) go to `KeyStorePort` and **never enter any event** (D14/D24). Instance basics (OIDC D23, DB, signing-key custody D24) are *surfaced* by the wizard but remain ordinary deployment config — the wizard reads/writes them, it does not invent a privileged actor. Additional daemons enroll via a per-machine flow reusing the D5 per-device credential. Wired: `server` setup route + `cli` (`doctor`/`setup`); config facts via `migrations/0009_instance_config.sql`.

**D39 — Credential custody extends `KeyStorePort`; init checks use a non-billable `HealthProbePort` (satisfies PRD FR-39/40).** `KeyStorePort` (D24) is extended beyond signing/shred keys to hold **LLM provider API keys and git PATs**; the daemon (thin worker, D18) reads provider keys to call providers and git creds for acquisition — keys stay in the trust boundary, never on the wire to the browser, never in the ledger. A new **`HealthProbePort`** runs **non-billable** connectivity/init checks (provider model-list/health endpoint — *not* a billed completion; git authenticated `ls-remote`; mount `stat`) and returns a health FSM `{ Reachable / Unreachable / Skipped }`. The probe **result** is a recordable fact; the **secret is not**. Key fields are write-only (set/replace, never echoed). This is IdeaPot's `doctor` — surfaced as both the web Setup & Health view and `cli doctor`. _(Folded-in lesson: the connectivity check must be the FREE probe, not a billed call — a billable "health check" is a latent cost defect.)_

**D40 — Filesystem acquisition + read-only host-mount capability (satisfies PRD FR-41).** Local-document access makes the **filesystem a first-class acquisition source** under the existing `AcquisitionPort` (extends FR-27's bash/URL/git with a filesystem reader in `adapters/acquisition`). Host paths are **read-only allowlist entries in the daemon capability manifest** (D5); the reader **canonicalizes and confines** every path to a mounted root (symlink-escape / `..`-traversal rejected, fail-closed). A mounted path composes with the session source allowlist (D37) by **intersection** — content is acquired only if the path is in *both* the manifest and the session set, and even then read-only. Docker-compose documents the host mounts (D27). **No write path: the daemon never mutates host disk.**

**D41 — MCP client + skills registry, seam-first (satisfies PRD FR-42).** A new **`McpClientPort`** (the application as an MCP host/client) and a **`SkillRegistry`** make registered MCP servers and skills available to Agents. **v1 ships the seam, not the invocation:** registration/configuration (versioned config facts; specs in `resources/mcp/` + `resources/skills/`; credentials to `KeyStorePort`) and the *treatment* of a future tool/skill result — a **machine-asserted utterance** (D2/D8, no manufactured certainty), **redacted before append** (D14), **sanitized** at the content boundary (D35), **capability-gated** like the daemon (D5) — are defined now; Agent invocation during the convergence loop is **deferred** (same pattern as `CriticPort` + D33.f seam-first), so activation is additive (no kernel/schema change). A registered-but-unused server/skill is surfaced honestly as available, not active. Wired: `application/ports/McpClientPort` + `SkillRegistry`; `adapters/mcp`.

**D42 — Generation pipeline: comment-as-prompt is a saga that freezes its output as a fact (satisfies PRD FR-43, added in the 2026-06-21 convergence/real-time reconciliation).** A comment used as a generation prompt drives the D34 saga: `decide` emits `GenerationRequested { redacted_envelope }` → the shell calls `ModelPort` (D18, daemon thin-worker, given bytes verbatim) → the utterance is **sanitized at the content boundary** (D35) → **maturity-gated routing** (D43) decides whether the produced content lands directly or is routed to a change-proposal → `decide` emits `GenerationProduced`. **Replay-as-fact (NFR-4):** the produced content is stored as a fact in `GenerationProduced`; replay re-reads that fact and **NEVER re-calls the model** — identical discipline to cost-as-facts (D28) and the D2 frozen-utterance rule, enforced by the D29 replay panic-adapter (a model call on the replay path is structurally unrepresentable). Live generation tokens stream to clients as **EPHEMERAL frames** (D45 `GenerationToken`, no SSE `id:`) — only `GenerationProduced` is durable; a stream interrupted mid-token commits nothing (the P0 `mid-token-no-commit` gate). The maturity gate is the **single shared append-time routing seam** with hand-edits (D43) — generation and human edits converge on one cold/settled decision point, never implemented twice. Wired: `application/process/generation` (saga) → the shared routing seam; `domain/artifact` `GenerationProduced` fact; `adapters/llm` (ModelPort).

**D43 — Region identity & maturity: maturity is a fold, identity is an opaque ULID (satisfies PRD FR-44, added in the 2026-06-21 convergence/real-time reconciliation).** Region maturity `{ cold | settled }` is a **fold over the event log, never a stored column** (NFR-4; same discipline as the D8/D30 fold-derived epistemic status — no `serde`/`sqlx` deserialization path can forge it). The maturity flip is the event `RegionRatified { region_id, cause: Manual { actor } | AutoPolicy { rule_id } }`. **Append-time routing seam (shared with D42 generation and hand-edits):** `cold` → the edit/generation lands directly (its optimistic version is checked, D46); `settled` → it is routed to a change-proposal → vote. There is **one** server-side append-time routing function for both edits and generation (never two). **Region identity = a stable opaque `RegionId` (ULID), NOT a text offset** — an offset is non-deterministic across replay (re-anchoring would move it), so identity is app-minted at the edge via `IdPort` (Pattern 3, like every other domain id) and hashed. Region structure evolves through explicit lineage events `RegionSplit { parent, [children] }` / `RegionMerged { [sources], result }`, each carrying an **explicit maturity / vote-inheritance rule** for the resulting region(s) (a split inherits the parent's maturity; a merge takes the max-friction maturity of its sources — fail-safe toward `settled`). **Auto-inferred maturity is an additive v2 superset** (a policy auto-emits `RegionRatified { cause: AutoPolicy }`) with **zero schema change** — the `AutoPolicy` cause variant ships in v1, only its producer is deferred (the seam-first discipline of D33/D41). Wired: `domain/artifact/region` (RegionId, maturity fold, split/merge lineage); the routing seam in `application`; projections + RegionId registry in `migrations/0010`.

**D44 — Consensus & ratification authority: authority is the outcome, the rule is pinned at round-open (satisfies PRD FR-45, added in the 2026-06-21 convergence/real-time reconciliation).** This **consumes D22 (source-inherited ACL); it does NOT extend it.** **Authority = outcome:** the system emits `RegionRatified` / applies a proposal **when the rule passes** — there is no separate "ratify" permission to hold or grant. The decision is a **pure, replayable domain service** `decide(votes, pinned) -> { Passed | Failed | Pending }` that **never reads live ACL or wall-clock** (D3/D11 — fixed-point, deterministic). **`RoundOpened` pins the entire decision rule as facts at round-open** (the D6 round-open-config-pin pattern, extended): `{ rule: { weight_model, threshold, quorum, lazy_window: Option }, eligibility: [{ voter_id, weight }], veto_holders: [voter_id] }`. The **eligibility snapshot is read from the D22 source-inherited ACL exactly once at round-open**; later ACL mutations never change a past round (replay-safe — identical to D33.e's eligible-set-frozen-at-proposal-open defense). Weight-model v1 default = **1p1v**; W2/W3/W4 weighting is the **same `decide()` fold over a different `RoundOpened` population** (additive v2, no new evaluator). The decision discipline is **consent / reasoned-objection:** a reasoned `Veto`/objection **monotonically short-circuits to `Failed`** until resolved, and is **preserved as dissent even when overruled** (D33.g dissent ledger); the deadlock fallback is a **2/3 supermajority**. **Lazy-consensus fires only via `TimerFired` / `RoundClosed { timeout }` events and is SUPPRESSED during clock-freeze (D36)** — silence during a freeze is never a pass (D16, self-consistent with D9). **Bootstrap (no admin, D33.f):** authority is inherited from source contribution (D22); an **empty roster is fail-closed (`Failed`)**. Events: `RoundOpened`, `VoteCast { ballot: Approve | Reject | Veto }`, `TimerFired` / `RoundClosed`, `RegionRatified`. Golden fixture **`golden_consensus_log`** (8 single-event-mutation assertions: threshold / quorum / veto / eligibility / fail-closed / replay / bootstrap), mutation-gated like every other golden (D29/D32). Wired: `domain/deliberation/consensus` (the `decide` fold) + `domain/deliberation/round` (RoundOpened rule-pin), reading the D22 snapshot.

**D45 — Real-time transport & ephemeral separation: SSE down, POST up, the event store is the bus (satisfies PRD FR-46, added in the 2026-06-21 convergence/real-time reconciliation; refines the D5/D25/D26 browser↔server transport).** **server→client = SSE** (a single stream); **client→server = ordinary POST commands** (expected-version + idempotency-key, Pattern 4) plus small fire-and-forget presence POSTs. **HTTP/2 is required.** Reconnect uses **`Last-Event-ID` = the projection offset / per-stream seq** — the **event store itself is the replay buffer** (no separate broker), so a reconnecting client pulls the gap deterministically; presence is **snapshot-on-connect, never resumed**. The **`wire` SSE envelope is a tagged union:** `DurableFrame { event_id: seq, fact }` (which sets the SSE `id:` line) vs `EphemeralFrame { Presence | GenerationToken | ConflictNotice }` (which carries **no `id:`**) — so ephemeral frames can never pollute the resume cursor. **inter-instance (server↔server) change bus = Postgres `LISTEN/NOTIFY` = event-store-as-bus (no direct RPC); the daemon↔server path is UNCHANGED — per D5/D18/D25 the daemon is a credential-less thin worker that dials out and pulls via `JobQueuePort`, so it is NOT a `LISTEN/NOTIFY` participant:** `NOTIFY` is an **id-only doorbell** ("seq N changed"), the truth is always the `Last-Event-ID` pull, with a periodic seq-reconcile backstop for missed notifies; facts and presence ride **separate channels**. **INVARIANT: ephemeral presence/cursor data NEVER enters a durable table or the Provenance DAG** (D8/D16 — zero judgment weight; reinforces D21). Ephemeral state lives behind a **`PresencePort`** (local daemon = in-memory; hosted = an **UNLOGGED** table or transient-NOTIFY fanout — *open sub-decision:* hosted v1 single- vs multi-instance, defaulting to multi-instance-safe behind the port). New ports: **`PresencePort`**, **`ChangeFeedPort`** (a `PgListener` feed + a scripted test-double), **`DeliveryFaultPort`** (drop/delay/reorder fault injection for tests); reuses the existing **`PresenceBusPort`** (D21) and **`ClockPort`** (D3, deterministic time). **Transport-evolution note:** this refines the **browser↔server** transport recorded in D5/D25/D26 from WebSocket to **SSE (down) + POST (up)** and adds an **inter-instance (server↔server)** change-propagation bus on Postgres `LISTEN/NOTIFY` — the **daemon↔server channel is unchanged** (D5/D18/D25 dial-out thin worker); the D5 invariants are **preserved unchanged** — server-authoritative state, the versioned envelope, at-least-once → command-id idempotency (Pattern 4), and daemon-dials-out. P0 epic-gate tests: **ephemeral-leak canary** (+ an inject-leak mutant for anti-vacuous, D32), `last_event_id_gap_free`, **convergence-under-loss**, **NOTIFY-missed-recovery**, **mid-token-no-commit**; golden harness **`realtime_truth_harness`**. Wired: SSE endpoint + POST command routes in `server`; `adapters/{changefeed (PgListener), presence}`; the `wire` SSE envelope union; UNLOGGED presence table in `migrations/0011`.

**D46 — Concurrency & conflict: block-level optimistic concurrency, explicitly not CRDT (satisfies PRD NFR-7, added in the 2026-06-21 convergence/real-time reconciliation).** Concurrent block edits use **block-level optimistic concurrency**: a command carries the **expected version**; a stale version returns a **409 conflict** and the client **rebases** (composes with the SSI re-decide interlock of Pattern 4 / the Port-Signature Discipline). **CRDT is explicitly rejected as the spine** — a CRDT spine would pollute the hash-chained Provenance DAG with character-level ops and fight both deterministic replay (D3/D13) and the consensus fold (D44); this is the same reasoning as D4 (no OT/CRDT until free-text co-edit is a real feature). A **presence soft-lock** is an advisory "X is editing here" hint only (no lease, no lock-server — it is ephemeral presence, D45/D21). A **real conflict is non-destructive:** the losing edit is preserved and shown **side-by-side** (never silently dropped — the D16 "lose, never manufacture" discipline applied to content). **CRDT-readiness seam — `ContentBuffer`:** block content is produced by an **ephemeral buffer** and **materialized to a snapshot fact at commit**, so a CRDT engine can be a **v2 drop-in behind that seam without touching the spine** (the snapshot fact, not the char-ops, is what the ledger records). **Revisit trigger** (recorded, not guessed): reconsider CRDT only if the same-block conflict rate exceeds **2–5%** or the median concurrent editors per block exceeds **1.2**. Wired: optimistic-version check + the `ContentBuffer` snapshot fact in `domain/artifact`; the 409→rebase outcome in `application` (Port-Signature Discipline); the side-by-side non-destructive presentation in `web`.

**Rejected alternative — AgentFS (Turso) as a session-isolation / audit / host-mount substrate.** AgentFS (Turso) was evaluated and **REJECTED** for v1: (1) its **append-only audit is strictly weaker** than the hash-chained, signed, externally-anchored tamper-evident Provenance DAG (NFR-2 / D1 / D7); (2) **per-database isolation is the wrong boundary** for a multiplayer convergence engine (the unit of isolation is the region/round, not a per-agent database); (3) a **FUSE/NFS host-mount widens the trust boundary** versus the read-only `AcquisitionPort` host mount (D40, canonicalized + confined + read-only); (4) **recording every tool call** is a D14 secret-leak path (secrets must never enter durable storage). Host reads remain on the D40 `AcquisitionPort`. *Possible future revisit:* an **ephemeral per-agent scratch sandbox** could reconsider AgentFS post-v1 **behind a dedicated port**, **never as a source of truth** (the spine stays the event-sourced ledger).

**Testability seams (recorded for the new ports).** `ModelPort` (D18) carries a **deterministic test-double** (CI = a canned-by-prompt-hash stub; live-LLM = a gated lane, consistent with the D32 cassette/fault third adapter); the D45 ports — `PresencePort`, `ChangeFeedPort` (scripted test-double), `DeliveryFaultPort` (drop/delay/reorder injection) — each carry a conformance suite (D32) with the anti-vacuous inject-mutant control (the ephemeral-leak canary's leak-mutant; a delivery fault the harness must surface, never pass vacuously).

**No implicit owner constraint (D22/D23/D27 reinforcement).** The data model must contain no implicit privileged `owner`/`admin` role; any such concept is demoted to a non-privileged provenance tag. This is a direct consequence of D33.f and the founding anti-capture thesis.

### Port-Signature Discipline

Clean port signatures must not hide semantics that the application is *required* to handle (a hidden critical case is a correctness bug, not an abstraction win):
- **`LedgerWriterPort` surfaces serialization conflict.** A Postgres `SERIALIZABLE` 40001 conflict must reach the application as a typed outcome; the application **re-runs `decide()` on fresh state** (a stale read produced the conflict) — never a blind retry that would lose or duplicate intent.
- **`NotificationPort` exposes a delivery-status FSM** (`Queued / Sent / Delivered / Confirmed / Failed`). `Ok(())` ≠ delivered; the D9 lazy-consensus "silence ≠ yes" guarantee depends on confirmed delivery, so the status is a typed outcome the application records as a fact.

### Test & CI Determinism Gates

**D29 — CI determinism gates + risk-scored chaos/contract battery.** Encoded from story 1. Core gates: golden-master byte-identical replay (D13); drop-projections → rebuild → identical (D1); reducer-crate import lint (D3/D31); float-deny in the consensus path (D11); replay path uses a **panic-adapter** on every port (network calls structurally un-representable, stronger than a zero-call assert); upcaster total + idempotent property tests (D13); `decide↔evolve` consistency (stateful proptest).

Highest-leverage tests sit at the shell/boundary, not the pure core (Murat: the central risk lives where the LLM utterance is frozen and in the adapters, not inside `decide`). Prioritized battery (impact × likelihood, /25):

| # | Test | Score |
|---|------|-------|
| 1 | Postgres SSI conflict → re-decide contract (testcontainers; 40001 visible, fresh-state re-run) | 20 🔴 |
| 2 | ModelPort provider-failure cassette suite (disconnect/429/truncation/malformed/filter/retry-dup) | 20 🔴 |
| — | Constitution: folded-hash == pinned-hash (perturb → panic) | 20 🔴 |
| — | Constitution: interpreter determinism (fixed-point, no float/map-order/locale) | 20 🔴 |
| — | Constitution: static admissibility validator (majority negative cases + validator mutation) | 20 🔴 |
| 7 | Conformance-suite mutation test (anti-vacuous meta-gate) | 16 🔴 |
| 4 | NotificationPort delivery-confirmation chaos (drop/delay/dup/reorder → no false auto-approve) | 15 🔴 |
| — | Constitution: policy-input event-sourcing (live state → replay diverges, positive control) | 15 🔴 |
| — | Constitution: descent hash-chain (4 break kinds each rejected, clean chain accepted) | 15 🔴 |
| — | Constitution: temporal firewall (self-deal rejected, benign next-round passes) | 15 🔴 |
| — | Constitution: monotonic anti-capture ratchet (remove guard → faction-favorable passes) | 15 🔴 |
| — | Constitution: liveness-after-amendment (admissible chain never bricks) | 15 🔴 |
| — | Constitution: capture-resistance simulation (sub-threshold coalition cannot unilaterally ratify — **evidence, not proof**) | 15 🔴 |
| 5 | JobQueue SKIP-LOCKED exactly-once-claim + visibility timeout | 12 🟠 |
| 6 | Upcaster corpus total + idempotent | 12 🟠 |
| — | Interpreter totality fuzz (adversarial nested constitutions, bounded halt) | 12 🟠 |
| 3 | Replay panic-adapter gate | 10 🟡 |
| 8 | AnchoringPort (Rekor) chaos (pre-anchor facts valid; anchor = separate FSM event) | 9 🟡 |
| — | Genesis integrity / start-refusal on tamper | 10 🟡 |
| — | WS consumer-driven contract (Pact): optimistic comment ↔ authoritative body | 9 🟡 |
| — | Clock/Rng/Id determinism contract | 8 🟡 |

Stateful ports require **three adapters** (narrowed mock + real-testcontainers + cassette/fault). Capture-resistance is explicitly labeled *evidence, not proof* — the kernel owns only mechanism invariants; real collusion/sybil/social-engineering is a layered trust/identity concern outside the kernel (stating this prevents the "tests pass = capture-proof" false-green).

### Decision Impact Analysis

**Implementation sequence:** (1) workspace scaffold (D31) + domain crate purity lint + `ClockPort`/`RngPort`/`IdPort` + golden-master harness (D13/D29) — nothing is correct without the determinism substrate; (2) ledger + `LedgerWriter/Reader` with serialization-conflict surfacing (D1/D7, Port-Signature Discipline); (3) Decider + Process Manager skeleton (D30/D34); (4) constitution interpreter + Genesis/Amended events + folded==pinned self-check (D33/D33.a/D33.b) — the highest-leverage substrate, built before any feature consumes policy; (5) `JobQueuePort` + `ModelPort` thin-worker + redaction (D18/D19); (6) server (Dioxus+Axum) + WS + auth (D5/D22/D23/D25/D27); (7) web projection rendering (D26). Conformance suites + chaos battery (D32/D29) accompany each port from its first commit.

**Cross-component dependencies:** D33's interpreter sits inside the D30 pure core and is gated by the D13 golden-master + the D33.b self-check; D18's redaction is a D30 pure transform feeding the D34 saga; D29's panic-adapter depends on the D31 narrow ports; the D33.e directional classifier depends on signed-direction types in the domain crate; D33.g telemetry depends on D8 epistemic status + D16 conservation. The constitution's `min_reducer_version` couples D33.b versioning to D13 reducer versioning — kept a subset check, not a cross-product.

### Strategic Notes (deferred, higher-leverage — carried to later steps / PRD)

- **Constitution self-dogfood evolution** — the constitution evolves *through the system's own convergence machinery*, keeping self-organization (the power to change structure) inside the system (Dr. Quinn, Meadows level 4–5). D33.a–g make this safe; the activation is the deferred governance layer (D33.f).
- **Epistemic-status as a first-class information flow at the moment of human judgment** — surface blast radius + epistemic debt *at signing time*, not just in the audit afterward (Meadows level ~6; higher leverage than any crate boundary). Candidate FR for the next PRD pass.

## Implementation Patterns & Consistency Rules

_These conventions exist so that multiple independent AI coding agents (and humans) produce compatible, deterministic code — specified tightly enough that two agents reading the same rule cannot diverge into different bytes. Derived from a step-5 adversarial party-mode (Amelia, Winston, Murat, Paige). The central finding: the canonical serialization rule is the determinism keystone and was the most under-specified — it is promoted here to a frozen byte-level spec with golden vectors, separated from wire/storage serialization. The governing principle (Winston): the domain stays pure; these rules pin **who, outside the pure domain, owns IDs, time, and bytes.** Enforceability principle (Paige): a rule a lint or the type system can enforce must not live only in prose._

### Pattern 0 — Determinism Keystone (mandatory, lint-enforced)

All agents MUST:
- The `domain` crate forbids `std::time`, `rand`, `fs`, and network imports — enforced by a `clippy.toml` `disallowed-methods`/`disallowed-types` deny set and by the crate's dependency graph (no I/O crates). All such inputs arrive via ports (`ClockPort`, `RngPort`, `IdPort`) as recorded events (D3/D30).
- No `f32`/`f64` anywhere in a hashed or consensus/constitution type — banned by `disallowed-types`; `rust_decimal::Decimal` only (D11).
- Hashing goes through a **single canonical codec** (Pattern 1), never `serde_json` — a `CanonicalBytes` newtype is constructible only by the codec, and hash functions accept only `CanonicalBytes`, so routing ad-hoc serde output into a hash is structurally impossible. `serde_json` is on the domain crate's disallowed-import list.
- Epistemic status transitions only via events; **domain enums and aggregate structs carry no `serde`/`sqlx` derives** (the scope is enums + aggregates, not ID newtypes/DTOs). The only path to `Approved` is `evolve` applying an `ApprovalGranted` event (D30; certainty is the asymmetric `Witnessed<T, Judgment>` type-state).
- Domain code returns `Result<T, DomainError>` only — no `unwrap`/`expect`/`panic!` (clippy deny + CI `-D warnings`); panic is reserved for the replay panic-adapter (D29).

### Pattern 1 — Canonical Serialization (frozen byte-level spec; the determinism keystone)

A dedicated canonical codec (in `crates/kernel/src/canonical.rs` — a `kernel` primitive below `domain`, so `wire`/`web`/`daemon` never drag it into WASM; goldens still live in `crates/domain/tests/golden/`; zero I/O deps, **not** `serde_json`) produces the bytes that every hash is computed over. **Canonical bytes are for hashing only and are never transmitted; wire JSON is a separate `serde` snake_case serialization; the Postgres row is a third.** Mixing them is a defect (Paige C4). The spec is frozen and versioned by a `canonical_version` byte prefix:

| Aspect | Rule |
|---|---|
| Map key order | Unicode-scalar (Rust `str` `Ord`) ascending, UTF-8 bytewise — never locale, never UTF-16/JCS |
| Struct field order | An append-only wire contract (reordering is a breaking change), or encode as a sorted map |
| Whitespace | none (`{"a":1,"b":2}`) |
| Float | not representable in any hashed type (banned by lint; codec has no float variant; encountering one is a hard error, never silent) |
| Decimal | `rust_decimal`, `.normalize()` (strip trailing zeros: `1.50`→`"1.5"`, `-0`→`"0"`, no exponent), plus a declared **max scale** for consensus math with over-scale inputs rejected at ingestion |
| Integers | minimal big-endian / minimal-decimal, no leading zeros; the `arbitrary_precision` serde feature is forbidden in the dependency graph (it changes number encoding); never route a `u64 > 2^53` through `f64` |
| `Option::None` | omit the key entirely (never `null`); `skip_serializing_if`, `flatten`, and `untagged` are forbidden in hashed types |
| Enum tag | externally-tagged, hand-written (`"Asserted"` / `{"Variant": …}`); variant names are an append-only wire contract; `untagged` forbidden |
| Strings | NFC-normalized at the ingestion boundary with the invariant `NFC(s) == s` validated there (macOS NFD hazard); the codec then emits bytes verbatim (no re-normalization in the hot path) |
| Hash algorithm | **SHA-256** → lowercase hex (boring, audit-ubiquitous, Rekor-compatible; BLAKE3 is a one-line alternative if profiled) |

**Golden vectors** live in `crates/domain/tests/golden/`: per event/value, `{input, expected canonical-bytes (hex), expected SHA-256}`, run across a platform × serde-version × Rust-release matrix, regenerated only by an explicit command; any byte drift fails CI. The conformance/mutation gate requires that a mutant encoder (e.g. one that leaves `HashMap` ordering or `skip_serializing_if` on) **fails** the golden — otherwise the golden is vacuous (D29/D32).

### Pattern 2 — Hash Chain

- **Preimage = the full event header MINUS its own hash field, and MUST include `prev_hash`.** Payload-only hashing is a security hole (an `actor`/header forgery would go undetected). Concrete form: `canonical_version ‖ domain_separation_tag ‖ prev_hash ‖ canonical(schema_version + event_id + actor + recorded_at + payload)`.
- **Design B (opaque id):** `event_id` is an independently-assigned identifier included in the preimage; the hash depends on the id, never the reverse (no circularity). (Design A content-addressing — `event_id = event_hash` — is the documented alternative if producer-side idempotency requirements change.)
- Genesis `prev_hash` = 32 zero bytes. **Chain scope is per-aggregate-stream** (event-sourcing idiom), not global.
- **The hash is computed once over the as-written bytes; verification re-reads the stored bytes.** Upcasters (D13) apply only to the in-memory projection **after** hash verification — re-serializing and re-hashing an upcast form would silently break the entire ledger chain (the single most expensive omission to avoid — Winston).

### Pattern 3 — Identity & Time (resolves the uuidv7 / domain-purity contradiction, Paige C1)

- The **domain never mints IDs or timestamps** (uuidv7 needs a clock + RNG — that would violate Pattern 0). The originating **edge mints IDs via `IdPort`** (client for user actions, daemon for system reactions) and passes them as command parameters; the persistence adapter stamps `recorded_at` via `ClockPort` at append time. A bonus: a client-minted real uuidv7 makes optimistic-comment reconciliation free (no temp-id↔real-id correlation; command_id carries idempotency).
- Postgres 18 `uuidv7()` is used only for **hash-excluded surrogate row PKs**; domain identity is app-minted and hashed — keep the two separate.
- **Time = `i64` Unix epoch milliseconds, UTC**, enforced at ingestion (reject tz-aware/non-UTC; reject negative).
- **Ordering = per-stream sequence number, never the timestamp** (same-millisecond collisions). `recorded_at` is a fact attribute, not a sort key.
- **`recorded_at` is stamped by the appending authority (server/daemon) only; client time is advisory/untrusted.** Durations (D9 lazy-consensus windows, D33.c dwell filter) are computed from authoritative `recorded_at` deltas as integer millisecond comparisons (`elapsed_ms >= threshold_ms`); **`now()` is forbidden in `decide`/`evolve`** — window expiry/dwell satisfaction enter the domain only as timestamped events (`TimerFired`, `WindowClosed`) emitted by the edge via an injected clock. Monotonic clocks are an adapter concern for in-process timeouts only and are never persisted.

### Pattern 4 — Command Idempotency (at-least-once → exactly-once effect)

- **Idempotency key = `(stream_id, command_id)`**, where `command_id` is a client/edge-minted uuidv7. Enforced by a `UNIQUE(stream_id, command_id)` constraint **and** a dedup check evaluated inside the same `SERIALIZABLE` transaction as the append (belt and suspenders against the TOCTOU race of two concurrent redeliveries).
- The emitted event carries the origin `command_id`; redelivery returns the first outcome (re-derived by the pure `decide` from folded state — no second event, no stored response needed).
- **SSI 40001 interlock:** a serialization conflict surfaces to the application (Port-Signature Discipline), which re-runs `decide()` on fresh state (never a blind retry, ≤ 3 attempts then `Conflict`); if a competing transaction has already committed the same `command_id`, the re-decide observes it and returns the existing outcome. `(member, round)` is provenance, not a key.

### Pattern 5 — Crate Boundaries, Wire DTOs, Process Managers, Upcasters

- **The wasm/native boundary is a crate boundary, not a feature flag.** Cargo feature unification is additive workspace-wide, so a transitive `ssr`/adapter dependency reachable from the WASM crate breaks the wasm32 build. Therefore: the **`adapters` crate exists only in the `ssr` dependency tree**, and the hydrate/WASM crate sees only the `domain` crate and a `wire`/`contracts` crate (DTOs shared by web + server, adapter-free).
- **Wire DTOs are named `XxxWire`** (paired with the `PgXxxRow` storage DTOs) and live in the `wire`/`contracts` crate, so the domain types are never exposed to Dioxus directly (which would force a `serde` derive and violate purity). Dioxus server-fn transport serialization is a third, volatile layer distinct from both canonical hashing and wire DTOs; the wire envelope `{schema_version, command_id, kind, payload}` rides *inside* the server-fn payload, it is not replaced by the transport. Server-fn errors map `domain error → stable code → ServerFnError`.
- **Process managers** are pure `react(event) -> Vec<Command>` functions in `crates/application/src/process/`; they dedupe on `event_id` and their state is a derived projection (not a separate ledger) (D34).
- **Upcasters** use a registry keyed `(kind, from_version)` with chained application and frozen `XxxVN` structs in `crates/domain/src/upcasters/`. The `schema_version` field ships on every event/envelope from day one; the upcaster **infrastructure is deferred until the first real migration** ("field now, machine later" — Winston), at which point the D13 golden-replay gate applies.
- **Error codes** are a single source of truth in `crates/domain/src/error/codes.rs` as `fn code(&self) -> &'static str` returning `SCREAMING_SNAKE` strings (e.g. `"COMMENT_NOT_FOUND"`); this namespace is separate from Postgres SQLSTATE numbers (Paige C3).

### Pattern 6 — Naming Lexicon (closes naming divergence)

| Meaning | Command | Event | Server fn |
|---|---|---|---|
| create | `AddX` | `XAdded` | `add_x` |
| remove | `RemoveX` | `XRemoved` | `remove_x` |
| modify | `EditX` | `XEdited` | `edit_x` |
| transition | `ApproveX` / `RejectX` | `XApproved` / `XRejected` | `approve_x` |
| read | — | — | `get_x` / `list_xs` |

- **Forbidden verbs:** `Create`, `Delete`, `Update`, `Change`, `Post`, `Fetch`, `Load`, `Do`. No `Event`/`Command` suffix; nouns are singular; events are PascalCase past-tense, commands imperative.
- **Ports** are `XxxPort`; **adapters drop `Port` and prefix the concrete tech**: `PgCommentStore: CommentStorePort`. The role-noun set is fixed — `Store` (persistence), `Clock` (time), `IdGen` (ID), `Bus` (events), `Notifier` (outbound); `Repository`/`Gateway`/`Manager` are forbidden.
- **ID newtypes:** `struct CommentId(uuid::Uuid)` with fixed derives `#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]`.
- **Postgres:** snake_case plural tables, PK always `id uuid`, FK `<singular>_id`, index `idx_<table>_<cols>`; ambiguous plurals get a role-noun suffix (`analysis_records`).
- **Migrations:** `NNNN_name.sql` sequential (never timestamp-prefixed — avoids merge conflicts). **Crate features:** kebab-case (`test-kit`, `pg`).
- **Epistemic status lexicon:** `Asserted / Disputed / Confirmed / Retracted` (with a hand-written `as_wire()`). **Actor:** `struct Actor { kind: ActorKind, id: ActorId }`, `ActorKind = Agent | Human | System` (aligned with D8 epistemic status and D15 agency provenance).

### Pattern 7 — Artifact & Enforcement Strategy

A rule lives where it can be enforced, not merely documented:
- **`clippy.toml`** — time/rand/fs/net/float/`unwrap`/`panic` deny sets; `serde_json` disallowed in the domain crate.
- **Golden vectors** (`crates/domain/tests/golden/`) — canonical bytes + digests, mutation-gated.
- **Type definitions + single const registries** — the wire envelope and the error-code registry are enforced by the compiler.
- **`CONVENTIONS.md`** — only what the compiler cannot catch: the naming lexicon and the optimistic-vs-authoritative boundary table.
- **A real reference module + `xtask` scaffolding** (revised in step-6): rather than a frozen `templates/` copy (which rots and drifts from the real code), the canonical example is the actual reference aggregate module under `crates/domain/` (always compiles, never stale); `xtask` reads it to scaffold new aggregates. Agents follow a living reference, not a frozen copy.

### Pattern 8 — Frontend & Process Consistency

- **Optimistic-vs-authoritative boundary (kept as a rule, not UX detail):** comment creation may render optimistically (append-only, D4) then reconcile against the server-confirmed event by `command_id`; the **document body is never optimistic** — it changes only after a Change Proposal is applied server-side (single-writer, D4). Maintain this as an explicit table in `CONVENTIONS.md` so body-optimistic editing cannot leak in.
- Dioxus `Resource`/`Suspense` and signal mechanics are guidelines, not laws.
- The terms `effect-as-event` (D34), `actor`/agency (D15), and epistemic status (D8) are used consistently with the D1–D34 ledger; each appears with a one-line definition + example at first use.

### Enforcement summary — All AI agents MUST

1. Keep the `domain` crate pure (Pattern 0); never call `now()`/`rand`/`fs`/net inside it.
2. Hash only `CanonicalBytes` produced by the Pattern 1 codec; never `serde_json` for a hash.
3. Compose the `prev_hash` preimage exactly as Pattern 2 specifies; never re-hash an upcast form.
4. Mint IDs/time at the edge via ports (Pattern 3); order by per-stream sequence, never time.
5. Use `(stream_id, command_id)` idempotency with in-transaction dedup + `UNIQUE` (Pattern 4).
6. Keep adapters out of the WASM dependency tree (Pattern 5); expose `XxxWire`, never domain types, over the wire.
7. Follow the naming lexicon (Pattern 6) — forbidden verbs/role-nouns fail review.
8. Copy the `templates/` reference slice (Pattern 7) rather than reinventing structure.

These patterns are accompanied in CI by the D29 determinism battery, with the four step-5 keystone golden/chaos tests added: canonical-codec cross-platform/cross-version golden, clock-as-input replay (a `now()`-in-`decide` mutant must fail), Decimal-scale normalization, and `prev_hash` preimage tamper (changing `actor` alone must change the hash) — all mutation-gated so a vacuous green is impossible.

## Project Structure & Boundaries

_Step-6 maps the PRD's 10 features / FR-1..32 onto a concrete Cargo workspace, derived from D1–D34 and the step-5 patterns and hardened by a step-6 adversarial party-mode (Winston, Amelia, John, Dr. Quinn). Three findings reshaped the naive tree: (1) **structural** — a `kernel` primitive crate must sit below `domain` so `wire`/`web`/`daemon` don't drag the interpreter into WASM, `vote` folds into `Round`, and `consensus` is domain fold logic not an application service; (2) **organizing principle** (Dr. Quinn) — the domain is organized by rate-of-change (substrate / constitution / deliberation / artifact), not by mirroring the PRD's feature nouns, because a noun-per-aggregate layout silently freezes consistency decisions the domain hasn't yet proven (the same "freeze belief into a wall" error the crate-count cut already removed, one level down); (3) **completeness** (John) — several capabilities had no home, the critical one being **delivery-confirmed notification (D9)**, without which lazy-consensus is correctness-invalid._

### Complete Project Directory Structure

```
ideapot/                              # Cargo workspace
├── Cargo.toml                        # [workspace] members; shared dependency pins
├── clippy.toml                       # disallowed-methods/types: time/rand/fs/net/float/unwrap; serde_json banned in domain (Pattern 0)
├── rust-toolchain.toml               # Rust 1.96 pin
├── .sqlx/                            # sqlx offline query cache (SQLX_OFFLINE) — checked in; without it CI build fails day-1
├── CONVENTIONS.md                    # only what the compiler can't enforce: naming lexicon + optimistic/authoritative table
├── README.md   .env.example   docker-compose.yml   # self-host: server + Postgres 18 + companion OIDC (Authelia/Keycloak)
├── .github/workflows/
│   ├── ci.yml                        # build (-p per binary), clippy -D warnings, test
│   └── determinism.yml               # D29: golden replay, drop→rebuild, conformance mutation, panic-adapter, dep-graph guards
├── migrations/                       # NNNN_name.sql (sequential; never timestamp-prefixed)
│   ├── 0001_events.sql               #   append-only ledger (D1) + hash-chain columns (per-stream)
│   ├── 0002_projections.sql          #   disposable read-model cache (drop & rebuild, D20)
│   ├── 0003_processed_commands.sql   #   UNIQUE(stream_id, command_id) idempotency (Pattern 4)
│   ├── 0004_constitution.sql         #   genesis + amended events, content-addressed store
│   ├── 0005_notify.sql               #   delivery-receipt facts (D9)
│   ├── 0006_cost.sql                 #   LLM cost facts (D28)
│   ├── 0007_access.sql               #   source-inherited ACL snapshot facts (FR-24/26, D22)
│   ├── 0008_session_control.sql      #   convergence-automation pause/resume + input/source-set facts (D36/D37, FR-36/37)
│   ├── 0009_instance_config.sql      #   onboarding instance-config facts: providers/mounts/MCP/skill registration — NON-SECRET only (D38/D41, FR-38..42)
│   ├── 0010_convergence_governance.sql #  region lineage (RegionId ULID, split/merge) + maturity & consensus round/vote projections (D43/D44, FR-44/45) — DISPOSABLE projections (D20); the events live in 0001
│   └── 0011_presence.sql             #   UNLOGGED ephemeral presence table (D45) — EXPLICITLY separate from the durable event store / Provenance DAG; never hash-chained (D8/D16 invariant)
│                                     #   (00NN sequence per the migration naming convention; final numbers confirmable at story time)
├── resources/                        # versioned data, not code
│   ├── agents/                       #   agent prompts/definitions (versioned; prompt-version flows into provenance, D2/D33 philosophy)
│   ├── constitution/                 #   constitution-0 seed defaults + Session Config defaults (D33.f, labeled UNRATIFIED)
│   ├── capability-manifest/          #   capability allowlist instances incl. read-only host-mount paths (types live in `wire`; D5/D40)
│   ├── mcp/                          #   registered MCP server specs (NON-SECRET; creds → KeyStore) (D41)
│   └── skills/                       #   registered skill definitions (versioned; invocation deferred) (D41)
├── xtask/                            # golden-vector regen, `sqlx prepare`, aggregate scaffolding codegen (reads the real reference module)
└── crates/
    ├── kernel/                       # PRIMITIVES, zero behavior, zero internal deps (deps: rust_decimal, uuid[no v7-gen], sha2)
    │   └── src/{ids, canonical, hashchain, error/codes, epistemic[Witnessed<T,Judgment>], actor}.rs
    ├── wire/                         # contracts: XxxWire DTOs, envelope, capability-manifest types,
    │                                 #   SSE envelope tagged union: DurableFrame{event_id:seq,fact} (sets SSE id:) vs EphemeralFrame{Presence|GenerationToken|ConflictNotice} (no id:) (D45).
    │                                 #   deps: kernel ONLY (adapter-free, domain-free)
    ├── domain/                       # PURE. deps: kernel. forbids time/rand/fs/net/serde_json (clippy). Organized by RATE OF CHANGE:
    │   └── src/
    │       ├── substrate/            #   event vocabulary, decide/evolve fold, replay, upcasters, schema_version (most stable, central)
    │       ├── constitution/         #   fluid rule-as-data + total interpreter (CONFIRMED seam — own clock, D33)
    │       ├── deliberation/         #   round (absorbs VoteCast + Tally + config-pin; RoundOpened pins full rule+eligibility+veto_holders, D44) · proposal
    │       │                         #     · consensus (pure decide(votes,pinned)->Passed|Failed|Pending fold; consent/veto/2-3-fallback; golden_consensus_log, D44) · ratification (RegionRatified)
    │       ├── artifact/             #   document (root) · comment (own stream — hotspot) · grounding · anchoring-status
    │       │                         #     · region (RegionId ULID · cold|settled maturity FOLD · RegionSplit/RegionMerged lineage + inheritance, D43)
    │       │                         #     · generation (GenerationProduced replay-as-fact, D42) · ContentBuffer snapshot fact + optimistic version (CRDT-ready seam, D46)
    │       ├── access/               #   source-inherited ACL inheritance rules (FR-24/26 — a DOMAIN rule, not an adapter)
    │       ├── value/                #   shared VOs: Span(W3C selector) · Weight · BlastRadius · RoundConfig · ConstitutionSnapshot · ProvenanceRef
    │       └── tests/golden/  + tests/canonical_golden.rs   # include_bytes! golden vectors (Pattern 1)
    ├── application/                  # deps: domain, kernel, wire
    │   └── src/
    │       ├── ports/                #   ModelPort · LedgerWriter/Reader · JobQueuePort · KeyStorePort(+provider keys/PATs D39) · PresenceBusPort
    │       │                         #     · NotificationPort · AuthorizationPort · AnchoringPort · Clock/Rng/Id · CapabilityExecutorPort
    │       │                         #     · AcquisitionPort(+filesystem D40) · PromptStorePort · CriticPort (deferred-agent seam) · ContentRenderPort (D35)
    │       │                         #     · HealthProbePort (D39 non-billable) · McpClientPort + SkillRegistry (D41, invocation-deferred seam)
    │       │                         #     · PresencePort · ChangeFeedPort (PgListener feed + test-double) · DeliveryFaultPort (drop/delay/reorder injection) (D45)
    │       │                         #     [designed domain-dep-0 → promote to its own crate when daemon coupling proves it]
    │       ├── services/             #   synthesize(F3) · mediate(F4) · context(F8) · verify(F10) · export(F7)   [no consensus — that's domain]
    │       ├── process/              #   react(event)->Vec<Command> sagas: session_director · clarification(F2) · llm_call · convergence
    │       │                         #     · generation (comment-as-prompt saga, D42) · maturity-routing (ONE shared append-time edit+generation cold|settled seam, D43)
    │       ├── projections/          #   provenance(F7 DAG) · cost(D28) · canvas(F1) · status(F6) · wire_map (domain→wire assembly)
    │       └── testkit/              #   conformance (generic over port traits) + fakes/ (in-memory port impls)   [feature: test-kit]
    ├── adapters/                     # feature-gated; deps: ports + kernel + wire (NOT domain). Exists only in the ssr dependency tree.
    │   └── src/{pg, llm[emits cost fact; vendors the rustain StreamingProvider slice behind ModelPort — IdeaPot owns the D2 bundle bytes, D47/D48 fold], keystore[+provider keys/PATs D39; codex-keyring-store OS-keyring backend], presence[+UNLOGGED/transient-NOTIFY hosted D45], changefeed[D45 PgListener LISTEN/NOTIFY doorbell + seq-reconcile], notify, auth, anchoring[Rekor v1, D7], acquisition[+filesystem read-only D40], render[D35: md→sanitized HTML + diagram→SVG], mcp[D41 client, invocation deferred], health[D39 non-billable probe; reuses the vendored rustain connectivity_probe()]}/
    │       # sandbox/  — NEW feature-gated member (D47/D48): vendored codex-linux-sandbox + codex-sandboxing + codex-process-hardening behind CapabilitySandboxPort (bwrap/seccomp/Landlock); rama-free per ADR-A (codex_network_proxy hook cut); vendors ~20 codex-protocol types + codex-utils-absolute-path. daemon-only; never in the `pg`/server-only tree.
    ├── server/                       # DRIVING adapter: Dioxus SSR + Axum. composition root #1
    │   └── src/{main, bootstrap/assembly[+capability wiring], fns/, ws/[delta + presence], sse/[D45 single stream: Durable+Ephemeral frames, Last-Event-ID resume over HTTP/2], commands/[D45/D46 POST + expected-version + idempotency-key → 409 conflict], auth/, export route, setup route[D38 onboarding + Setup&Health]}.rs
    ├── web/                          # DRIVING adapter: Dioxus WASM, hand-built components (Tailwind + DESIGN.md tokens).
    │                                 #   3-view workspace: doc editor / convergence panel / Provenance DAG canvas (pan/zoom/time-scrub).
    │                                 #   deps: kernel + wire (+ application[ssr]-gated). download surface (F7). meets PRD NFR-6 (a11y).
    │                                 #   SSE consumer + Last-Event-ID resume (D45); side-by-side non-destructive conflict view + optimistic-rebase on 409 (D46).
    ├── daemon/                       # composition root #2: thin capability worker (D18) + round-tick scheduler (Session Master timer)
    └── cli/                          # composition root #3: migrate · replay · verify-chain · export · anchor · doctor (D39 health) · setup (D38)
```

### Architectural Boundaries

**Dependency rule (enforced by lint + CI):** `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`, with `web = kernel + wire (+ application under the ssr feature)`. The domain crate depends only on `kernel`; adapters depend on `ports`, not `domain`; composition roots (server/daemon/cli) are the only crates that see everything. **No `aggregates/X` imports `aggregates/Y`** — cross-boundary references go by ID + a shared `value/` VO. CI guards: (a) `web` built for `wasm32` links neither `adapters` nor `application`; (b) `cargo tree` shows `adapters → application` is one-way (no cycle via `testkit`).

**Dioxus honesty:** `dx` compiles the app crate twice (wasm `web` feature, native `server` feature); `#[server]` fn bodies call `application` under the `server` feature, so the real edge is `web[server] → application` and the wasm32 build excludes it. The build stays wasm-clean because `kernel`/`domain`/`wire` are structurally wasm-clean (Pattern 0 forbids time/rand/fs/net).

**Web workspace (3-view) & accessibility (`bmad-ux`, 2026-06-21):** the session workspace is a **3-view model** — (1) Document editor (primary), (2) Convergence panel (proposals/variants/votes), (3) **Provenance DAG canvas** as a first-class third view (pan/zoom/time-scrub for decision archaeology) — all hand-built Dioxus components on Tailwind + DESIGN.md tokens (no component library). The web adapter must meet **PRD NFR-6**: keyboard-complete operation *including the DAG canvas*, WCAG AA contrast for load-bearing text and epistemic-tier badges, `prefers-reduced-motion`, ARIA live regions for WS projection deltas + presence, epistemic-tier/consensus state never encoded by color alone (redundant icon/label/shape), and text-alternatives for the DAG and embedded diagrams. Authority for the concrete targets = `ux-designs/ux-IdeaPot-2026-06-21/DESIGN.md` (contrast targets) + `EXPERIENCE.md` (Accessibility Floor).

**API boundaries:** browser↔server = Dioxus server functions (typed RPC) + **SSE (down) + POST (up)** (projection deltas + presence, NFR-1; **refined from WebSocket by D45, 2026-06-21**). daemon↔server = persistent WebSocket, typed capability-id, daemon dials out (D5/D25) — **unchanged** (the daemon is not an SSE / `LISTEN-NOTIFY` participant). The wire envelope rides inside the server-fn payload; it is not the transport.

**Data boundaries:** `events` (append-only, the only source of truth, D1) ↔ projections (disposable cache, D20); idempotency via `processed_commands`; sensitive context crosses a boundary only post-redaction (D14/D18). The constitution lives in a content-addressed store keyed by hash (D33.b). Surrogate row PKs (`uuidv7()`) are hash-excluded; domain identity is app-minted and hashed (Pattern 3).

**Release boundary:** binaries are built individually (`cargo build -p server` / `-p daemon` / `-p cli`) — a `--workspace` build would unify features and link every adapter into every binary. Feature-gated `adapters` keep each image minimal (daemon links `llm`+`acquisition`+`sandbox`, not `pg`).

### Requirements → Structure Mapping

| PRD Feature (FR) | Primary home |
|---|---|
| 1. Document & Comment Canvas (FR-1–3) | `domain/artifact/{document,comment}` · `application/projections/canvas` · `server/ws` · `web` |
| 2. Async Clarification Loop (FR-4–6) | `domain/artifact/comment` (clarify state) · `application/process/clarification` · `adapters/llm` |
| 3. Batch Convergence + Proposals (FR-7–9) | `domain/deliberation/proposal` · `application/services/synthesize` · `application/process/convergence` |
| 4. Variants & Conflict Mediation (FR-10–12) | `domain/deliberation/proposal` (variants) · `application/services/mediate` |
| 5. Voting & Weighted Consensus (FR-13–16) | `domain/deliberation/{round (VoteCast+Tally), consensus (fold)}` · `domain/value/Weight` |
| 6. Convergence State Machine + ratification (FR-17–19, FR-32) | `domain/deliberation/round` (config-pin, state machine) · `application/process/session_director` |
| 7. Provenance DAG + export (FR-20–22, FR-31) | `kernel/hashchain` + `adapters/pg` (ledger) + `application/projections/provenance` + `services/export` + `server` route + `web` download + `cli export` |
| 8. Context Curator (FR-23–24) | `application/services/context` · `domain/access` (ACL) · `adapters/llm` |
| 9. BMAD Adapter & Local Daemon (FR-25–28) | `daemon` + `adapters/{acquisition,llm}` · cost via `adapters/llm`→`projections/cost` |
| 10. Grounding Verification & Lifecycle (FR-29–30) | `domain/artifact/grounding` · `application/services/verify` |
| Constitution (D33, meta) | `domain/constitution` (interpreter) + `domain/deliberation` (amendment via convergence) + `resources/constitution` (seed) |
| 11. Session Control & Configuration (FR-35–37) | `application/process/session_director` (automation pause/resume D36, cost-ceiling pause D28) · `domain/access` + `application` (source allowlist ∩ capability manifest D37) · config edits via `ConstitutionAmended` (D33) · `web` (control view) · facts in `migrations/0008` |
| 12. Onboarding & Instance Setup (FR-38–42) | `server` setup route + `cli` (`doctor`/`setup`) (D38) · `adapters/{keystore(+provider keys/PATs), health, acquisition(+filesystem), mcp}` (D39/D40/D41) · `KeyStorePort`/`HealthProbePort`/`McpClientPort`+`SkillRegistry` · `resources/{mcp,skills}` + capability-manifest host mounts · non-secret config facts in `migrations/0009` |
| 13. Generation Pipeline (FR-43) | `application/process/generation` (saga, D42) → the shared maturity-routing seam · `domain/artifact/generation` (`GenerationProduced` replay-as-fact) · `adapters/llm` (ModelPort, D18) · ephemeral `GenerationToken` frames via `server/sse` (D45) |
| 14. Region Identity & Maturity (FR-44) | `domain/artifact/region` (RegionId ULID, cold\|settled maturity fold, RegionSplit/RegionMerged lineage, D43) · the ONE shared append-time routing seam in `application` · projections + RegionId registry in `migrations/0010` |
| 15. Consensus & Ratification Authority (FR-45) | `domain/deliberation/consensus` (the `decide(votes, pinned)` fold) + `domain/deliberation/round` (RoundOpened rule-pin) reading the D22 ACL snapshot (D44) · `RegionRatified` (authority = outcome) · `golden_consensus_log` (D29/D32) · projections in `migrations/0010` |
| 16. Real-Time Transport & Concurrency (FR-46, NFR-7) | `wire` SSE envelope union (Durable/Ephemeral) · `server/{sse, commands}` (SSE down / POST up, HTTP/2, Last-Event-ID, D45) · `adapters/{changefeed (PgListener), presence}` · `PresencePort`/`ChangeFeedPort`/`DeliveryFaultPort` · optimistic concurrency + `ContentBuffer` snapshot fact (D46) · UNLOGGED presence in `migrations/0011` · `realtime_truth_harness` |

**Cross-cutting homes (gaps closed in step-6):**
- **Delivery-confirmed notification (D9) — correctness-critical:** `adapters/notify` + a `domain` delivery-receipt fact; the consensus fold consumes confirmed receipts as the opportunity-exhaustion quorum condition. Silence counts only against a delivered, confirmed receipt (presence ≠ delivery).
- **Session Master lifecycle:** `application/process/session_director` (mode swap, time circuit-breaker) driven by the `daemon` round-tick scheduler (the autonomous agent is deferred; the minimal lifecycle driver is not). It also owns **convergence-automation pause/resume (D36)** — while paused it emits no `TimerFired` / backstop `RoundClose`, so a frozen window never lazy-passes — and it enforces the **D28 per-Round cost-ceiling pause** (FR-35/36).
- **LLM cost / cost-aware routing (D28/FR-28):** `adapters/llm` emits a cost fact per call → `application/projections/cost` → routing reads the projection.
- **Identity & ACL (D22/D23, FR-24/26):** `adapters/auth` (identity, distinct from `keystore` which holds secrets) + `domain/access` (source-inherited ACL is a domain rule).
- **Deferred-agent seam (Devil's Advocate, Refuter):** `application/ports/CriticPort` exists in v1 (empty impl) so later agents are additive, not a rewrite. Constitution Guardian's seam is the `domain/constitution` interpreter.
- **Onboarding & instance setup (D38–D41):** `server` setup route + `cli doctor`/`setup` drive a re-runnable **Setup & Health** view; **secrets → `KeyStorePort` (never the ledger)**, non-secret config → `0009_instance_config` facts; `HealthProbePort` runs **non-billable** connectivity checks; host mounts are **read-only** capability-manifest entries (`AcquisitionPort` filesystem source); MCP servers + skills **register now**, Agent invocation is a deferred `McpClientPort`/`SkillRegistry` seam (machine-asserted + redacted + sanitized when activated). **Confers no authority** (D33.f).

### Integration Points & Data Flow

**Command flow:** the edge mints id + command_id via `IdPort` (Pattern 3) → server fn / WS → `application` use-case gathers port inputs → pure `decide` → events appended with hash-chain (`adapters/pg`, serialization-conflict surfaced → re-decide) → projection fold → WS delta → `web` signal render (optimistic comment / authoritative body, D26).

**LLM flow (saga, D34):** `decide` emits `LlmCallRequested { redacted_envelope }` → `application/process/llm_call` enqueues via `JobQueuePort` → `daemon` thin worker pulls, calls the provider with the bytes verbatim, returns `LlmUtteranceProduced` (frozen machine-asserted utterance, D2) + a cost fact (D28).

**Convergence flow:** clarification saga gates comments → `convergence` saga batches into proposals → round opens (pins `ConstitutionSnapshot`, D6) → votes fold into consensus under pinned rules → delivery receipts + opportunity exhaustion drive lazy-pass (D9) → ratification → document milestone (FR-32).

**External integrations:** OIDC IdP (`server/auth`), git/URL/wiki acquisition (`daemon`/`adapters/acquisition`), LLM providers (`adapters/llm`), Sigstore Rekor v2 (`adapters/anchoring`, D7), notification transport (`adapters/notify`).

### File Organization & Enforcement

- **Compiler/lint-enforced:** the dependency rule, Pattern 0 deny sets, the single error-code registry, the wire envelope type, `CanonicalBytes` gating.
- **Golden/CI-enforced:** canonical vectors (`crates/domain/tests/golden/`), the D29 determinism battery, the two dependency-graph guards (wasm-clean web, acyclic adapters↔application), per-binary release builds.
- **Document-enforced (compiler can't catch):** the naming lexicon and the optimistic/authoritative table in `CONVENTIONS.md`.
- **Living reference:** the actual reference aggregate module under `crates/domain/` is the canonical example (always compiles); `xtask` scaffolds new aggregates from it (no frozen `templates/` copy — it would rot).

## Architecture Validation Results

_Validation of the complete architecture (D1–D55, patterns P0–P8, project structure) against the PRD (FR-1..46, NFR-1..7). The architecture was pressure-tested by four adversarial party-mode rounds during authoring; this step is the consolidating coherence/coverage/readiness sweep._
> ⟢ **Scope note (2026-06-22):** this header originally read "D1–D34 / FR-1..32 / NFR-1..5"; corrected in place to **D1–D55 / FR-1..46 / NFR-1..7** to match the body, which was extended by the UX (D35), Session-Control (D36–37), Onboarding (D38–41), Convergence/Real-Time (D42–46, FR-43..46, NFR-6/7), Library-Adoption (D47/48), and Test-Design Decision (D49–55) reconciliations recorded in the subsections below.

### Coherence Validation ✅

**Decision compatibility.** No residual contradictions; every conflict surfaced during authoring was reconciled:
- D7 (Rekor v1 required) vs the step-6 defer suggestion → resolved by user ruling: **D7 unchanged, anchoring ships v1.**
- D9 (lazy consensus requires delivery-confirmed receipts) vs the absence of a notification path in the naive tree → closed in step-6 by `adapters/notify` + a domain delivery-receipt fact + consensus consuming confirmed receipts as the opportunity-exhaustion quorum condition.
- `consensus` location (application service vs domain) → unified as **domain fold logic** (removed the anemic-domain leak).
- D33 constitution-as-data vs D6 round-open pin → coherent: `ConstitutionSnapshot` is frozen into `RoundOpened`, so the math reads one source.

**Version compatibility.** Rust 1.96 · Dioxus 0.7.x + Axum 0.8 · PostgreSQL 18 · sqlx 0.9 · rust_decimal · ed25519-dalek · genai · Sigstore Rekor v2 — mutually compatible and version-pinned.

**Pattern & structure alignment.** Patterns P0–P8 (determinism keystone, canonical codec, hash chain, identity/time, idempotency, crate boundaries, naming, artifact strategy, frontend) directly support D1–D34; the rate-of-change crate structure (kernel/wire/domain/application/adapters/server/web/daemon/cli) enforces the dependency rule the patterns assume.

### Requirements Coverage Validation ✅

**Functional requirements.** All 16 features / FR-1..46 have an architectural home (see the step-6 Requirements→Structure mapping table). The reconciliation-added FRs map cleanly: FR-33 delivery-confirmed notification → D9 + `adapters/notify`; FR-34 shared rich-markdown/diagram rendering → D35 `ContentRenderPort`; FR-35 session config surface → `web` control view over the existing config (D6/D33); FR-36 convergence-automation clock-freeze → D36 (`session_director` timer suppression); FR-37 input/source set → D37 (session allowlist ∩ capability manifest); FR-38 onboarding/Setup&Health → `server` setup route + `cli doctor` (D38, infra-only/no-authority); FR-39 providers + non-billable checks → `KeyStorePort` custody + `HealthProbePort` (D39); FR-40 git/PAT → `KeyStorePort` + `AcquisitionPort` (D39/D40); FR-41 read-only host mounts → filesystem `AcquisitionPort` + capability manifest (D40); FR-42 MCP/skills → `McpClientPort` + `SkillRegistry` seam (D41); FR-43 comment-as-prompt generation → D42 (`GenerationRequested`→ModelPort→sanitize→maturity-route→`GenerationProduced` replay-as-fact); FR-44 region identity & maturity → D43 (opaque `RegionId` ULID + cold\|settled fold + split/merge lineage); FR-45 consensus & ratification authority → D44 (`decide(votes,pinned)` fold over the `RoundOpened`-pinned rule + D22 eligibility snapshot; authority = outcome); FR-46 real-time transport → D45 (SSE down / POST up / `LISTEN/NOTIFY` event-store-as-bus + ephemeral-frame separation).

**Non-functional requirements.** NFR-1 soft-real-time → Axum WS + presence bus + projection deltas. NFR-2 append-only/tamper-evident → D1 ledger + D7 hash-chain + signed checkpoints + Rekor. NFR-3 always-inspectable → D8 epistemic-status FSM + `projections/status` + ever-present provenance. NFR-4 reproducible → D3 reducer purity + D11 deterministic numerics + D13 schema versioning + golden-master replay. NFR-5 graceful degradation → D2 machine-asserted utterance + D8 record-without-fabricating + cassette/fault adapter + D29 panic-adapter. **NFR-6 accessibility (added 2026-06-21)** → the `web` adapter (3-view workspace incl. the keyboard-operable DAG canvas) per the UX spines' contrast/Accessibility-Floor targets (keyboard-complete, WCAG AA, reduced-motion, ARIA live regions, non-color-redundant epistemic/consensus encoding, DAG/diagram text-alt). **NFR-7 real-time convergence integrity (added 2026-06-21)** → D46 block-level optimistic concurrency (expected-version → 409 → non-destructive client rebase, losing edit preserved side-by-side; explicitly NOT CRDT, `ContentBuffer` v2 seam) + D45 ephemeral/durable separation (the ephemeral-leak canary, `last_event_id_gap_free`, convergence-under-loss, NOTIFY-missed-recovery, mid-token-no-commit gates; `realtime_truth_harness`); the SSE/`LISTEN-NOTIFY`/event-store-as-bus model also reinforces NFR-1.

**Open questions.** PRD Open Q5→D5, Q8→D10, Q9→D9, Q10 (vote-budget mid-round)→D6 round-pin (changes apply next round). All resolved.

### Implementation Readiness Validation ✅

Critical decisions documented with versions; patterns comprehensive and lint/golden-enforceable; project structure complete and specific; the first implementation story (workspace scaffold) is concretely defined. AI agents can implement consistently because divergence points are pinned by Patterns P0–P8 and the CI dependency-graph guards.

### Gap Analysis Results

**Important (non-blocking for architecture; blocking for epics):**
- ~~**PRD back-propagation pending.**~~ → ✅ **RESOLVED 2026-06-22.** The PRD has since been reconciled: PRD §0 carries the architecture / UX / session-control / onboarding / consent-model reconciliation notes, and **FR-18 (D9 backstop), FR-28 (D28 cost-as-facts), FR-33 (D9 delivery-receipt), source-inherited ACL, and constitution-as-data (D33) are all reflected in the PRD body**; the epics were generated against the reconciled PRD. *(Original note retained for provenance: "The architecture has outrun the PRD: D9 revises FR-18 (the 2h window becomes a backstop, not the primary trigger); the D9 notification / delivery-receipt requirement, D28 cost-as-facts, source-inherited ACL as a domain rule, and the D33 constitution-governance model are not yet in the PRD. A PRD update pass must reconcile these before epics/stories are generated, or epics drawn from a stale PRD will drift. The architecture itself is self-consistent and implementable independent of this." — that pass is now done.)*

**Minor / v1 scope boundary (seam ships v1, behavior deferred — all additive):**
- Constitution Guardian process (D33.f — only the `ConstitutionAmended` event type + admin-gated genesis ship v1); the constitution meta-convergence governance (D33.c–g dwell filter, doom-loop governor, anti-capture telemetry) is largely v2+; autonomous Session Master (only the minimal lifecycle driver ships); Devil's Advocate / Refuter (`CriticPort` empty impl); upcaster infrastructure (field ships, machine deferred to first migration); daemon-side digestion; multi-node presence; OTel export.
- Styling **resolved** (Tailwind + DESIGN.md tokens + hand-built components, DaisyUI rejected — step-3 stack + the 2026-06-21 UX reconciliation note below) and web/ component design **completed** by the `bmad-ux` workflow (3-view workspace + D35 rendering port); performance numeric targets (SM-1/SM-3 post-baseline); Postgres job-queue scale caveat (fine at team scale).

**Critical:** none.

### UX Reconciliation (2026-06-21)

A focused UX reconciliation pass (following the `bmad-ux` workflow; spines `ux-designs/ux-IdeaPot-2026-06-21/DESIGN.md` + `EXPERIENCE.md`, both `final`) folded the design rulings back into this architecture — all additive, no renumber of D1–D34 or the patterns:
- **D35 added** — `ContentRenderPort` + sanitization boundary: a single shared renderer, server-side markdown→sanitized HTML + diagram→static SVG, no script execution. Satisfies the new **PRD FR-34**. New feature-gated `adapters/render` member + the port entry in `application/ports/` and the D31 inventory.
- **`[ASSUMPTION: Tailwind]` resolved** — Tailwind CSS + DESIGN.md design tokens + hand-built components (DaisyUI rejected — would fight the bespoke editorial identity); system-font stacks + a self-host webfont seam (step-3 stack updated).
- **web/ 3-view workspace recorded** — Document editor / Convergence panel / first-class Provenance DAG canvas (pan/zoom/time-scrub), all hand-built Dioxus components (Architectural Boundaries note + the `web/` tree comment).
- **Accessibility** — the `web` adapter must meet the new **PRD NFR-6** (keyboard-complete incl. the DAG, WCAG AA, `prefers-reduced-motion`, ARIA live regions for projection deltas/presence, non-color-redundant epistemic/consensus encoding, DAG/diagram text-alternatives); authority = DESIGN.md contrast targets + EXPERIENCE.md Accessibility Floor.

With these, **architecture ↔ PRD ↔ UX are now consistent.** `status` remains `complete`.

### Session Control Reconciliation (2026-06-21)

A second focused reconciliation folded a per-session **Session Control & Configuration** surface (PRD §4.11, FR-35–37) into the architecture — all additive, no renumber of D1–D35 or the patterns:
- **D36 added** — convergence-automation **clock-freeze** (pause/resume). Pause/resume are append-only session-lifecycle facts; `application/process/session_director` derives the state and, while paused, emits no `TimerFired` (D9 opportunity exhaustion) or backstop `RoundClose`, so a frozen window never lazy-passes (D16). Determinism (NFR-4) holds because pause only changes which driver-emitted events exist; replay reads them verbatim (Pattern 3). Default 2h freeze, pinned per Round (D6). Satisfies **PRD FR-36**.
- **D37 added** — session-scoped **context-source allowlist**. The Input & Source Set is recorded as config facts; acquisition is admitted only on the **intersection** of the session allowlist and the D5 capability manifest (fail-closed, never widening); source-inherited ACL (D22/FR-26) is read-only. Satisfies **PRD FR-37**.
- **D28 extended** — optional **per-Round cost ceiling** (Session Config, pinned per Round); on breach, `session_director` pauses automation (D36) and flags rather than fabricating or overspending (NFR-5). Resolves the PRD cost-ceiling assumption. Supports **PRD FR-35**.
- **Distinction preserved** — FR-35 *rule edits* (threshold/budget/window) are `ConstitutionAmended` config amendments (D33); FR-36 *pauses* are session-lifecycle facts that suspend the clock without changing a rule. New `migrations/0008_session_control.sql`; no new port (existing `LedgerWriter/Reader`, `AcquisitionPort`, `session_director`).

With these, **architecture ↔ PRD ↔ UX remain consistent through FR-1..37.** `status` remains `complete`.

### Onboarding & Instance Setup Reconciliation (2026-06-21)

A third reconciliation folded a one-off **Onboarding** wizard (re-runnable as **Setup & Health**) into the architecture (PRD §4.12, FR-38–42) — all additive, no renumber of D1–D37 or the patterns:
- **D38 added** — onboarding is **infrastructure-only and authority-free** (D33.f): no admin/owner role created; non-secret config → auditable `0009_instance_config` facts; secrets → `KeyStorePort`, never the ledger. `server` setup route + `cli` `doctor`/`setup`. Satisfies **PRD FR-38**.
- **D39 added** — `KeyStorePort` extended to hold **provider API keys + git PATs** (still never in the ledger); new **`HealthProbePort`** runs **non-billable** connectivity/init checks (model-list/health endpoint, authenticated `ls-remote`, mount `stat`) returning `Reachable/Unreachable/Skipped`; key fields write-only. Satisfies **PRD FR-39/40**.
- **D40 added** — **filesystem becomes a first-class `AcquisitionPort` source** (FR-27 extension); host paths are **read-only** capability-manifest entries (D5), canonicalized + confined (path-escape fail-closed), composed with the session source allowlist (D37) by intersection. Satisfies **PRD FR-41**.
- **D41 added** — `McpClientPort` + `SkillRegistry`, **seam-first**: v1 registers/configures MCP servers + skills (config facts; creds → `KeyStorePort`); a future tool/skill result is pre-defined as a **machine-asserted utterance** (D2/D8), **redacted** (D14), **sanitized** (D35), **capability-gated** (D5); Agent invocation during convergence is **deferred** (additive, like `CriticPort`). Satisfies **PRD FR-42**.
- **Hard invariant reinforced** — secrets (API keys, PATs, signing keys) live only in `KeyStorePort`; init-check *results* are facts, the *secrets* never are. New `migrations/0009_instance_config.sql`; new ports `HealthProbePort` + `McpClientPort` (+ `SkillRegistry`); new `adapters/{health, mcp}` + `keystore`/`acquisition` extensions; `resources/{mcp,skills}`.

With these, **architecture ↔ PRD ↔ UX remain consistent through FR-1..42.** `status` remains `complete`.

### Convergence, Real-Time & Generation Reconciliation (2026-06-21)

A fourth reconciliation (from a 2026-06-21 party-mode readiness session, all DECIDED) folded the convergence-engine core — comment-as-prompt **generation**, **region identity & maturity**, **consensus / ratification authority**, **real-time transport**, and the **concurrency / conflict model** — into the architecture (PRD §4.13 **FR-43–46 + NFR-7**) — all additive, no renumber of D1–D41 or the patterns:
- **D42 added** — **Generation pipeline.** Comment-as-prompt generation is the D34 saga `GenerationRequested` → `ModelPort` (D18) → sanitize (D35) → maturity-gated routing (D43) → `GenerationProduced`. **Replay-as-fact** (the produced content is the durable fact; replay never re-calls the model — the cost-as-facts D28 discipline, enforced by the D29 panic-adapter); live tokens are EPHEMERAL frames (D45), so an interrupted stream commits nothing. The maturity gate is the **ONE** routing seam shared with hand-edits. Satisfies **PRD FR-43**.
- **D43 added** — **Region identity & maturity.** Maturity `{cold|settled}` is a **fold**, never a stored column (NFR-4); the flip is `RegionRatified { cause: Manual | AutoPolicy }`. `cold` lands directly (optimistic-version-checked, D46); `settled` routes to change-proposal→vote — at a single server-side append-time seam shared with D42. **Identity = opaque `RegionId` (ULID), not a text offset** (offset is replay-non-deterministic); `RegionSplit`/`RegionMerged` lineage carry an explicit maturity/vote-inheritance rule. Auto-inferred maturity is an additive v2 superset (the `AutoPolicy` variant ships v1, producer deferred — zero schema change). Satisfies **PRD FR-44**.
- **D44 added** — **Consensus & ratification authority** (consumes D22, does **not** extend it). **Authority = outcome** (no separate ratify-permission). Pure replayable `decide(votes, pinned) → Passed|Failed|Pending` that never reads live ACL or wall-clock; `RoundOpened` **pins the entire rule + eligibility snapshot + veto-holders as facts** at round-open (D6 pattern), eligibility read from the D22 ACL exactly once (replay-safe). v1 = 1p1v; weighting is additive v2 over the same fold. Consent/reasoned-objection (a `Veto` monotonically short-circuits to Failed, dissent preserved when overruled; 2/3-supermajority deadlock fallback). Lazy-consensus fires only via `TimerFired`/`RoundClosed` and is suppressed during clock-freeze (D36); empty roster fail-closed (D33.f). Golden fixture `golden_consensus_log` (8 single-event-mutation assertions). Satisfies **PRD FR-45**.
- **D45 added** — **Real-time transport & ephemeral separation.** **server→client = SSE** (single stream), **client→server = POST** (expected-version + idempotency-key) + fire-and-forget presence POSTs; **HTTP/2 required.** Reconnect = `Last-Event-ID` (the event store **is** the replay buffer); presence = snapshot-on-connect. The `wire` SSE envelope is a tagged union — `DurableFrame{event_id:seq}` (sets `id:`) vs `EphemeralFrame{Presence|GenerationToken|ConflictNotice}` (no `id:`). **inter-instance (server↔server)** change bus = Postgres `LISTEN/NOTIFY` = event-store-as-bus (id-only doorbell + `Last-Event-ID` pull + seq-reconcile backstop; separate fact/presence channels); the **daemon↔server path is unchanged** (D5/D18 credential-less dial-out worker, not a `LISTEN/NOTIFY` participant). **INVARIANT: ephemeral presence/cursor NEVER enters a durable table / the Provenance DAG** (D8/D16; reinforces D21). New ports `PresencePort` / `ChangeFeedPort` / `DeliveryFaultPort` (+ reuse `PresenceBusPort` D21, `ClockPort` D3). P0 gates: ephemeral-leak canary (+leak-mutant), `last_event_id_gap_free`, convergence-under-loss, NOTIFY-missed-recovery, mid-token-no-commit; harness `realtime_truth_harness`. **Transport-evolution flag:** this **refines** the browser↔server transport of **D5/D25/D26** from WebSocket to **SSE+POST**, and the change-bus to `LISTEN/NOTIFY`; the D5 invariants (server-authoritative, versioned envelope, command-id idempotency, daemon-dials-out) are preserved unchanged. The legacy NFR-1 / "API boundaries" WS phrasing in the older sections is superseded for browser↔server by D45 (left in place per the additive/no-overwrite rule). Satisfies **PRD FR-46**.
- **D46 added** — **Concurrency & conflict.** Block-level **optimistic concurrency** (expected-version → 409 → client rebase), **explicitly NOT CRDT** (a CRDT spine would pollute the hash-chained DAG with char-ops and fight deterministic replay + consensus; same reasoning as D4). Presence soft-lock = advisory only; real conflict is **non-destructive** (losing edit preserved side-by-side — the D16 "lose, never manufacture" discipline applied to content). **`ContentBuffer` seam** (ephemeral buffer → snapshot fact at commit) makes CRDT a v2 drop-in without touching the spine. Revisit trigger: same-block conflict rate > 2–5% or median concurrent editors/block > 1.2. Satisfies **PRD NFR-7**.
- **Rejected — AgentFS (Turso)** as a session-isolation / audit / host-mount substrate: append-only audit is weaker than the hash-chained tamper-evident DAG (NFR-2); per-database isolation is the wrong boundary for a multiplayer convergence engine; FUSE/NFS host-mount widens the trust boundary vs the read-only `AcquisitionPort` (D40); recording every tool call is a D14 secret-leak path. Host reads stay on D40; a future ephemeral per-agent scratch sandbox could revisit it post-v1 behind a dedicated port, never as a source of truth. (Recorded above with the decisions and in the rejected-alternatives note.)
- **New ports** `PresencePort` / `ChangeFeedPort` / `DeliveryFaultPort` (D45) + the `ContentBuffer` seam (D46) added to the D31 port inventory and `application/ports/`; **new migrations** `0010_convergence_governance.sql` (region lineage + maturity & consensus round/vote projections, disposable per D20) and `0011_presence.sql` (UNLOGGED, explicitly outside the durable event store); **testability seams** recorded for `ModelPort` (canned-by-prompt-hash stub + gated live-LLM lane) and the D45 ports.

With these, **architecture ↔ PRD ↔ UX remain consistent through FR-1..46 + NFR-7.** `status` remains `complete`. (Carryover precondition ~~unchanged~~ ✅ **resolved 2026-06-22**: the standing PRD reconciliation pass — including FR-43..46 / NFR-7 and the D45 transport refinement — has run; the PRD §0 reconciliation notes reflect it and the epics were generated against the reconciled PRD.)

### Library-Adoption Reconciliation (2026-06-22) — codex-rs + rustain

A fifth reconciliation folds two **already-decided** library-adoption plans into the architecture — the **codex-rs adoption plan** (`research/technical-library-adoption-plan-research-2026-06-22.md` §1–§6) and the **rustain ModelPort-slice investigation** (`implementation-artifacts/investigations/rustain-modelport-reuse-investigation.md`, now COMMITTED). All edits are **additive** — no renumber of D1–D46 or Patterns P0–P8, the determinism substrate is untouched, and **D45 (browser↔server SSE/POST transport) is explicitly unchanged** (all reuse lands daemon-side; D45 leaves the daemon↔server dial-out path alone). The two resolved ADRs enter the ledger as additive notes:

- **D47 added (= ADR-A) — Outbound (D5) egress boundary.** **App-level typed-capability gating is the D5 outbound boundary for v1**; the network-level egress proxy (`codex-network-proxy` / `rama`, alpha) is **DEFERRED to v2** as additive defense-in-depth behind a NEW **`EgressProxyPort` seam** (a seam note only — **not a built port in v1**). IdeaPot already chose app-level typed gating (no `bash $STRING`; typed capability-id + structured args; D37 intersection; D40 read-only canonicalized mounts) and the OS sandbox (bwrap+seccomp+Landlock) already confines the worker; `rama` is alpha and the wrong v1 risk on the security path. **Concrete consequence:** the sandbox Extract **cuts the `codex_network_proxy` import** from the vendored `codex-sandboxing` (managed-proxy hook → no-op) so the vendored slice stays **rama-free and M-effort**. Revisit `EgressProxyPort` when a concrete egress-exfiltration threat is in scope or `rama` reaches a stable release. _(Authority: research §2 ADR-A. Alias: ADR-A.)_

- **D48 added (= ADR-B) — Policy language for the capability authorizer.** The daemon capability authorizer is a **CLOSED typed allowlist** (capability-manifest enum, evaluated by `match`), **NOT Starlark**. **This is REQUIRED by D33** — "No DSL — if there is no evaluator, there is no evaluator to audit" (D33.b "interpreter total & bounded, non-Turing-complete"); D33 is the **binding reason**. Importing Starlark would re-introduce exactly the evaluator that the kernel/constitution discipline rejects, into the security-critical daemon path, for a capability set narrow enough to express as a closed enum. Therefore **`codex-execpolicy` is REFERENCE-ONLY** (its matrix *vendor-and-wrap* grade was conditioned on adopting Starlark; that condition is now "no"). The authorizer is an `application` guard before `AcquisitionPort`/`CapabilityExecutorPort` dispatch (the D37 session-allowlist ∩ capability-manifest intersection, fail-closed). _(Authority: research §2 ADR-B; cites **D33**. Alias: ADR-B.)_

**Reuse placement — every reused crate/slice sits daemon-side, behind a port, OFF the replay path (D1/D3/D13/D29).**
- **Extract (codex):** `codex-linux-sandbox` + `codex-sandboxing` + `codex-process-hardening` → the NEW feature-gated **`adapters/sandbox`** member behind the NEW daemon-internal **`CapabilitySandboxPort`** (exposed to the server via the existing `CapabilityExecutorPort`); vendors ~20 `codex-protocol` types (~90% reduction) + `codex-utils-absolute-path`; effort **M**, security-critical. The policy decision (`transform(request)->argv`) is a pure `match` (deterministic); the launched-process I/O is the recorded **D5 capability-execution event**; the daemon never replays.
- **Vendor-and-wrap (codex):** `codex-model-provider-info` → the model-capability **catalog** feeding `ModelPort` tier-routing (D28/FR-28) + D2 model-id pinning (cut the codex-api types dep).
- **Vendor-and-wrap (rustain):** the `StreamingProvider` slice (~12 files) → the existing **`adapters/llm`** member behind the **EXISTING `ModelPort`** (**no new port**). MIT, user-authored, **reqwest 0.12 (rustls) — dep-aligned, introduces NO new version conflict** (contrast the rejected `codex-rmcp-client` reqwest 0.13 three-way pin). This **resolves the research §5/§6 rustain gate to vendor-and-wrap.** **GUARDRAIL (investigation Deduction 2):** IdeaPot owns the **D2 bundle canonical value-object in `domain`**; vendored rustain types (`StreamChunk`/`UsageInfo`/…) stay **adapter-internal** and NEVER cross into `domain`/ledger or define canonical bytes (the D13 golden vectors stay IdeaPot's). The slice is a pure dial-out invoked only by the D34 saga; replay re-reads `UtteranceRecorded`/`GenerationProduced` and the **D29 panic-adapter** makes a model call on the replay path structurally unrepresentable.
- **Adopt-as-dep (codex):** `codex-process-hardening` (daemon pre-`main` hardening, binary edge — no port); `codex-keyring-store` (self-host OS-keyring `KeyStorePort` backend, D24/D39).
- **Reference-only:** `codex-execpolicy` (per D48); `codex-secrets`/`age` (D14 per-subject crypto-shredding reference — not a dependency).
- **Defer behind seams:** `codex-network-proxy`/`rama` (D47/ADR-A, v2 `EgressProxyPort`). **REBUILD** `McpClientPort` on a CURRENT `rmcp` directly — **do NOT vendor `codex-rmcp-client`** (its reqwest 0.13 three-way pin is a hard blocker); preferred reference = rustain's `adapters/mcp` (idiomatic rmcp-1.0); invocation stays deferred (D41).

**Net port impact:** the **only genuinely new BUILT port is `CapabilitySandboxPort`**. `ModelPort` already exists (rustain adds none); `EgressProxyPort` is a v2 seam note only. The daemon links `llm`+`acquisition`+`sandbox` (not `pg`); none of these touch `domain`, so the wasm-clean `web` build and the Pattern-0 reducer-purity lint are untouched.

#### Third-party vendoring & NOTICE (license hygiene — research §4)

Covers **both** vendored bodies of code:

- **codex (Apache-2.0).** Create `third-party/codex/` holding a **verbatim copy of codex's `LICENSE` (Apache-2.0) AND `NOTICE`**; vendored dirs (`adapters/sandbox`, the vendored `codex-protocol` slice) live under or reference it. **Retain original copyright headers** in every vendored file (§4(a)/§4(c)). **State changes** (§4(b)): each modified file carries a header (`// Vendored from openai/codex (Apache-2.0); modified for IdeaPot — see MODIFICATIONS.md`) and a per-vendored-crate **`MODIFICATIONS.md`** records the cuts (network-proxy hook removed, protocol slice vendored, deps trimmed, renames). **Aggregate NOTICE** (§4(d)): surface codex's NOTICE in IdeaPot's distribution NOTICE / third-party-licenses output in **both** the OSS tarball **and** the commercial/hosted image. **Keep Apache files Apache** — do not relicense to MIT; IdeaPot's own crates stay MIT.
- **rustain (MIT, user-authored).** The vendored `StreamingProvider` slice in `adapters/llm` preserves the **MIT copyright + license text** (copy rustain's `LICENSE` into the vendored dir); MODIFICATIONS recorded alongside the codex ones.
- **CI guard:** a **`cargo-deny` / `cargo-about`** license check + a test that **fails if a vendored file loses its header or the NOTICE is missing** — registered in the Story-1.1b fail-closed gate registry (gate `license_header_notice`).

With these, **architecture ↔ PRD ↔ UX remain consistent through FR-1..46 + NFR-7**, the determinism substrate (D1/D3/D11/D13/D29) is unchanged, and D45 is untouched. `status` remains `complete`.

### Test-Design Decision Reconciliation (2026-06-22) — TEA blockers B1–B5 + three seams

A sixth reconciliation folds the **party-mode consensus on the system-level Test Design's open decisions** (`test-artifacts/test-design-architecture.md` blockers B1–B5 + three TBD seams) into the architecture — all **additive**, no renumber of D1–D48 or Patterns P0–P8; the determinism substrate (D1/D3/D11/D13/D29) and D45 are untouched. Decided under the standing rule (per spec + long-term correctness). Authority: `planning-artifacts/test-design-decisions-2026-06-22.md`. Through-line: *the system may be slow, uncertain, overruled, or compromised — it may never hide which one it is* (D16 at every layer).

- **D49 (= B1) — State-inspection SLA + STALE watermark.** Convergence-state inspection reads a materialized projection (never a live fold): **P95 ≤ 200 ms**; every response carries an `as-of` ledger-sequence watermark and is labeled **STALE** (never served as current) when the projection lags beyond threshold. A stale read served as current = manufactured certainty (D16). Quantifies **PRD NFR-3**. UX surface `convergence-watermark` (EXPERIENCE.md).

- **D50 (= B2) — Bidirectional `RedactionPort` (egress) + crypto-shred; CLOSES the D30 open egress item.** Secret redaction is symmetric to D14/D18 ingress: a deterministic pre-append egress transform (regex/entropy/known-secret registry — **no model-based detection**, which would break replay) redacts in place and emits `EgressRedactionApplied` (epistemic-debt), with a recorded salt for byte-identical replay. Utterances are stored as **ciphertext under a per-entry key (reuse D14)** so a secret discovered *after* anchoring is removed by **key-revocation / crypto-shred** honored across ledger and export — the entry stays byte-identical, the plaintext becomes unrecoverable (NFR-2 preserved; the ledger never mutates). Post-anchor discovery *automation* is a v1 seam / v2 behaviour (manual revoke in v1). "No secret found" carries 0 assurance — never stamps `verified-clean` (D16). New event `EgressRedactionApplied`.

- **D51 (= B3) — Grounding machine floor = verifiability, not veracity.** A deterministic adapter-time check recorded as a fact (`SourceSnapshotCaptured`): the ref resolves (2xx / content-hash) **and** the normalized claim is mechanically contained (contiguous substring within the first 2048 chars, or token-overlap ≥ threshold). Required strength = f(blast radius) from graph topology, encoded **per-tier as constitution DATA (D33)**. The floor is **necessary, not sufficient** — semantic sufficiency stays the human tier (0 machine weight, D16; refines D10). FR-8's hard "≥1 ref or not emitted" gate is unchanged. New event `SourceSnapshotCaptured`.

- **D52 (= B4) — Dissent lineage as a first-class objection lifecycle.** A *reasoned objection* (FR-45) is a distinct deliberative act, not a ballot field and not a projection: `ReasonedObjection { objection_id, proposal_id, raised_by, region, rationale, supersedes }` → `ObjectionResolved { objection_id, cause: Withdrawn | OverruledBySupermajority { ratification_id, dissenting_vote_cast_ids } }`. `VoteCast { ballot: Consent | Reject | Abstain }` carries no rationale and no `is_dissent`. Ratification predicate (the D43 fold) = *supermajority ∧ no UNRESOLVED ReasonedObjection*. The overrule is a recorded relationship; **overruled ≠ resolved**; rationale is preserved verbatim and reachable via archaeology (FR-21), byte-identical (the answer is logged, not recomputed — *the fold may summarize its output but never consume its inputs*). New events `ReasonedObjection`, `ObjectionResolved`; migration 0010. Satisfies **PRD FR-45/FR-21**.

- **D53 (= B5) — Dependency-health state-enum oracle.** Each external dependency exposes a state enum `{ healthy | degraded | down | unknown }` + `as-of`; **`unknown`/stale ⇒ degraded, never healthy** (fail-visible). Health is an edge probe = **presence** (UNLOGGED, migration 0011), never a ledger event (would poison replay). Architecture owns the enum (the test oracle); UX (EXPERIENCE.md) owns the rendered copy. Makes NFR-5 "degrade visibly" a falsifiable, user-facing acceptance criterion. UX surfaces `health-banner-{llm|mcp|mount|daemon|transport}`.

- **D54 (= #6) — Cost-ceiling vs clock-freeze: distinct events, one automation-gate.** `CostCeilingEngaged/Released { projected_cost_cents, ceiling_cents }` (extends D28) and `UserFreezeEngaged/Released` (D36) are distinct facts folded into one derived **automation-gate** (automation runs iff no gate is engaged). Cost is snapshotted into the event, never recomputed at replay (NFR-4). **Authority boundary:** a cost-release may never emit a user-freeze-release (the machine must not synthesize human intent — the automation-layer form of "silence ≠ yes").

- **D43 elaboration (= #7) — Region maturity revert is fold-only, no upcaster.** Confirmed: maturity `{cold|settled}` is a pure fold; reopen (FR-19) is a **forward-only `RegionReopened { region_id, cause, by }`** event the fold consumes; there is **no stored maturity column/flag**. "Upcaster" applies only to event-schema migration (pure/total/idempotent), never to maturity revert — maturity dropping on reopen is the system *losing* certainty, which D16 permits. New event `RegionReopened`; migration 0010. (No new decision ID.)

- **D55 (= #8) — Shared `NotificationPort` delivery FSM; only `Confirmed` is consent.** One delivery-status FSM `{ Queued / Sent / Delivered / Confirmed / Failed }` emitted as facts; **only `Confirmed` (an inbound positive ack)** satisfies the D9 "silence ≠ yes" consent gate — never Sent, Delivered, or a timeout. The live FSM lives in the adapter; the lazy-consensus fold consumes `DeliveryConfirmed`/`DeliveryFailed` facts (Pattern 3 — never live state). `DeliveryFaultPort` (seeded drop/delay/reorder) is defined once and shared by E3 + E8 (gate `delivery_fault_seam_shared`). Reinforces the D9 Port-Signature Discipline.

With these, **architecture ↔ PRD ↔ UX remain consistent through FR-1..46 + NFR-7 and the resolved TEA test-design decisions**; D1–D48 and the determinism substrate are unchanged. `status` remains `complete`.

### Architecture Completeness Checklist

**Requirements Analysis**
- [x] Project context thoroughly analyzed
- [x] Scale and complexity assessed
- [x] Technical constraints identified
- [x] Cross-cutting concerns mapped

**Architectural Decisions**
- [x] Critical decisions documented with versions
- [x] Technology stack fully specified
- [x] Integration patterns defined
- [x] Performance considerations addressed _(architecturally; numeric targets are post-baseline per PRD SM-1/SM-3)_

**Implementation Patterns**
- [x] Naming conventions established
- [x] Structure patterns defined
- [x] Communication patterns specified
- [x] Process patterns documented

**Project Structure**
- [x] Complete directory structure defined
- [x] Component boundaries established
- [x] Integration points mapped
- [x] Requirements to structure mapping complete

### Architecture Readiness Assessment

**Overall Status:** READY FOR IMPLEMENTATION (all 16 checklist items confirmed; no Critical Gaps) — **the one required precondition (run a PRD reconciliation pass, D9/D28/D33, before generating epics) is ✅ satisfied as of 2026-06-22**: the PRD §0 carries the reconciliations, FR-18/28/33 reflect D9/D28/D33, and the epics were generated against the reconciled PRD.

**Confidence Level:** High — the architecture passed four adversarial party-mode rounds and its central tension (trustworthy non-deterministic AI output under an immutable-audit mandate) is operationalized end-to-end.

**Key Strengths:**
- A determinism substrate (D1/D3/D11/D13 + Pattern 0/1) that makes immutable-audit replay a *proven*, not hoped-for, property.
- Kernel/Constitution separation (D33) that keeps the audit substrate rigid and the legitimacy policy fluid without freezing governance into types.
- Anti-vacuous test discipline (D29/D32) that prevents false-green determinism gates.

**Areas for Future Enhancement:**
- ~~PRD reconciliation (above) — first priority.~~ ✅ **Done 2026-06-22** (PRD §0 reconciled; epics generated against it).
- Activate the deferred governance/agent layers (D33.c–g, Critic agents, autonomous Session Master) as additive epics.
- Styling confirmed and `bmad-ux` web component design completed (2026-06-21 UX reconciliation: D35 rendering port, Tailwind+tokens, 3-view workspace, NFR-6 a11y); set performance targets after baseline.

### Implementation Handoff

**AI Agent Guidelines:** follow D1–D34 and Patterns P0–P8 exactly; respect the dependency rule and CI guards; treat the canonical codec, hash-chain preimage, and edge-minted identity/time rules as non-negotiable; consult `CONVENTIONS.md` + the living reference aggregate for anything the compiler can't enforce.

**First Implementation Priority:** scaffold the Cargo workspace — `kernel`, `wire`, `domain` (with the reference aggregate + `tests/golden/`), `application` (ports + testkit), `adapters` (feature-gated), `server` (Dioxus fullstack + Axum SSR), `web`, `daemon`, `cli`, plus `clippy.toml` deny-sets, `.sqlx/`, `xtask`, `migrations/0001_events.sql`, and the D29 golden/determinism CI harness. This scaffold story establishes every determinism and dependency-rule guard before feature work begins.

