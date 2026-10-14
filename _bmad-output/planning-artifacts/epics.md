---
stepsCompleted: [1, 2, 3, 4]
inputDocuments:
  - _bmad-output/planning-artifacts/prds/prd-IdeaPot-2026-06-20/prd.md
  - _bmad-output/planning-artifacts/architecture.md
  - _bmad-output/planning-artifacts/ux-designs/ux-IdeaPot-2026-06-21/EXPERIENCE.md
  - _bmad-output/planning-artifacts/ux-designs/ux-IdeaPot-2026-06-21/DESIGN.md
  - _bmad-output/planning-artifacts/briefs/brief-IdeaPot-2026-06-20/brief.md
  - _bmad-output/planning-artifacts/briefs/brief-IdeaPot-2026-06-20/addendum.md
  - _bmad-output/brainstorming/brainstorming-session-2026-06-20-001.md
---

# IdeaPot - Epic Breakdown

## Overview

This document provides the complete epic and story breakdown for IdeaPot, decomposing the requirements from the PRD, UX Design, and Architecture into implementable stories.

IdeaPot is a **team convergence engine for AI-generated artifacts**: comments attach to an AI-drafted Artifact; the system clarifies intent, batches input, and proposes evidence-backed changes; the team votes on Change Proposals and Variants; agreed changes apply while disputes carry over; and every step is recorded in an immutable Provenance DAG. The MVP wedge is BMAD-method workflow outputs. Two principles govern every requirement: *trust is the scarce resource* (when uncertain, the system stays silent) and *power is neutralized by structure, not policy*.

**Stable IDs.** FR IDs (FR-1…FR-46) and NFR IDs (NFR-1…NFR-7) are global and stable per the PRD; reference requirements by ID, not position. Architecture decisions are cited as `D1…D46` and patterns as `P0…P8`.

## Requirements Inventory

### Functional Requirements

**§4.1 Document & Comment Canvas**
- **FR-1** — Import a BMAD workflow output (via the Adapter) as an **Artifact** to start a session: renders with stable span anchors, retains the source reference (for Source Grounding + access inheritance), and re-importing an updated source creates a new Artifact version (no silent overwrite).
- **FR-2** — Anchor a **Comment** to any Artifact span: stores anchored span + author + timestamp; anchors survive applied Change Proposals (re-anchor or mark stale, never silently drop); all Members see all Comment Threads.
- **FR-3** — Real-time multiplayer: multiple Members view/comment concurrently without collision or overwrite; a Member sees others' new Comments without manual refresh (soft-real-time).
- **FR-34** — Rich-markdown & diagram rendering across the document body, Change Proposals, Variants, and Comments via a **single Shared Renderer**; Comments are first-class rich-markdown objects (markdown toolbar + Write/Preview); output is sanitized with no script execution; a failed diagram/math source degrades to a legible placeholder, never executed/raw unsafe output.
- **FR-43** — Comment-as-prompt generation: `@ai`/`/draft` in a Comment flips the composer to generation mode and populates the target region as a distinct **Prompt card** with a hueless "✦ AI draft · from {author}'s prompt" marker (never the trust color); recorded as a distinct generation event in the DAG, traceable to the prompt-Comment; a `cold` region is populated directly, a `settled` region is routed as a change-proposal → vote.

**§4.2 Async Clarification Loop**
- **FR-4** — Detect ambiguous Comments: assess intent/Blast Radius clarity; mark `clarifying` vs `clarified` (model-based, heuristic bar).
- **FR-5** — Iteratively clarify with the author on the Comment Thread until intent/Blast Radius are clear: each Clarification posted as an Agent-attributed reply and recorded; leaves `clarifying` only on author confirmation (or recorded decline); async, non-blocking.
- **FR-6** — Infer and present **Blast Radius** before any Change Proposal is generated; author can confirm/correct.

**§4.3 Batch Convergence & Change Proposals**
- **FR-7** — Open and collect a **Convergence Round** of all currently-`clarified` Comments; still-`clarifying` Comments are excluded and remain for a later Round.
- **FR-8** — Generate **Source-Grounded Change Proposals** per actionable clarified Comment: every Proposal carries ≥1 grounding reference (ungroundable proposal is **not emitted**); records originating Comment(s)/Member(s) as causal chain; intent-faithful (no scope expansion beyond the confirmed Blast Radius).
- **FR-9** — Lock in approved author intent so downstream voting concerns adoption, not re-interpretation: a locked Proposal records the approving Member + context; editing a locked Proposal's intent requires a new Proposal.

**§4.4 Variant Comparison & Conflict Resolution**
- **FR-10** — Detect **Conflicts** among clarified Comments/Proposals that cannot all be satisfied; surface conflicting items; no silent merge into one Proposal.
- **FR-11** — Generate competing **Variants** for a Conflict, each independently Source-Grounded and tagged to its Conflict.
- **FR-12** — Fact-grounded mediation: present verifiable references relevant to a Conflict (no fabricated context); recorded in the DAG.

**§4.5 Voting & Weighted Consensus**
- **FR-13** — Vote for/against a **Change Proposal** from the Vote Budget; allocation cannot exceed remaining budget; each Vote attributed and recorded.
- **FR-14** — Pairwise vote on **Variants**: preferences resolve to a ranked/selected Variant that becomes the carried Change Proposal.
- **FR-15** — Finite **Vote Budget** per Round (Session Config, default 5): concentratable for intensity, resets each Round, enforced and visible.
- **FR-16** — Compute **Weighted Consensus** Σ(approval × weight)/Σ(weight) vs a configurable threshold (default 75%); flag high-naive/low-weighted as fragile (pseudo-consensus); display level + threshold per section. *(Reconciled by FR-45: in v1 this is the fragility signal + the deferred explicit-weighting seam, not the pass/fail gate.)*
- **FR-45** — **Convergence decision rule (consent model)**: authority is the outcome (no unilateral lock-in; any override is a recorded vote-equivalent act); source-inherited fail-closed eligibility (FR-26; empty/unknown roster passes nothing); one-person-one-vote in v1 (role/explicit weighting deferred via the FR-16 seam); settle on **no unresolved reasoned objection** with dissent preserved even when overruled; **2/3-supermajority** deadlock fallback; lazy-consensus on change-proposals only, suppressed during Clock-Freeze, never producing a region's first Ratification; quorum + rule parameters pinned at round-open. *(Filed under §4.5 per the PRD — the consent rule reconciles FR-16; relocated here from §4.13 in the readiness review 2026-06-22.)*

**§4.6 Convergence State Machine**
- **FR-17** — Partial convergence: at Round close, apply agreed Change Proposals and carry over disputed ones; always report what is agreed/disputed/applying.
- **FR-18** — **Lazy Consensus (opportunity-based)**: silence counts as approval only after a confirmed **Delivery Receipt** (FR-33) + an elapsed active-window + positive quorum; the wall-clock window (Session Config, default 12h) is a backstop; if the backstop fires while delivery is unconfirmed the item defers/escalates (never lazy-passes); an active dispute before finalization cancels it.
- **FR-19** — Reopen an applied/agreed section for **localized re-divergence** scoped to that section; reopen + trigger recorded.
- **FR-32** — **Section Ratification** (all section Proposals agreed/applied, no open disputes) and **Document Milestone** (all sections ratified → Artifact **Ratified**); reopening un-ratifies; recorded.
- **FR-33** — **Delivery-confirmed notification** of pending items: notify each Member of items awaiting their response; record an append-only **Delivery Receipt** (delivered + seen/acknowledged), distinct from presence; consumed by FR-18 for Opportunity Exhaustion.
- **FR-44** — **Region maturity & ratification**: each region `cold | settled`, **derived from recorded events** (not a stored flag); `cold` accepts direct edits + AI generation; `settled` is reached only by an explicit `RegionRatified` act; post-settle changes route to a change-proposal → vote; reopening returns a region to `cold`; recorded.

**§4.7 Provenance DAG**
- **FR-20** — Record every convergence event immutably as append-only nodes/edges in the **Provenance DAG**, each linking to its causal predecessors; no in-place edit/delete.
- **FR-21** — **Decision archaeology** traversal: from any applied change, reach its originating Comments, Variants, evidence, and Votes — for any historical decision.
- **FR-22** — Record **Ignored Warnings** (flagged concern + proceeding Member + timestamp) without blocking the action (record, not gate).
- **FR-31** — Preserve and **export** the Provenance DAG in machine-readable form without loss of causal links; reproduces apply/carry-over/lazy-approve transitions; preserves attribution for audit.

**§4.8 Context Curator (minimal)**
- **FR-23** — Assemble **relevance-scoped, source-grounded context** for the Synthesizer (fabricated context excluded); supply a relevance signal usable by FR-16.
- **FR-24** — Maintain the individual/shared boundary as a **permission boundary**: never surface context a Member isn't entitled to per source ACLs (FR-26).

**§4.9 BMAD Adapter & Local Daemon**
- **FR-25** — Import BMAD outputs via the **BMAD Adapter** without manual reformatting; preserve the source reference for Source Grounding + access inheritance.
- **FR-26** — **Source-inherited access boundaries**: inherit ACLs from the input source (URL/git); a Member without source access cannot view the corresponding content/Comments; access decisions recorded.
- **FR-27** — **Context acquisition via the Local Daemon** (bash output, URLs, git repositories) within the team trust boundary; acquired context attributable to a source.
- **FR-28** — **Intelligence-tiered model routing**: cheap models for acquisition, frontier for digestion, by task type (phase-independent); record each invocation's cost/usage (tokens, model id, price) as an append-only provenance fact; per-session cost auditable; cost-aware routing reads recorded cost.

**§4.10 Grounding Verification & Lifecycle**
- **FR-29** — Member verification/deprecation of grounding resources: deprecation requires proposing a replacement, the team is notified and must agree (reusing the consensus mechanism); deprecation + replacement + consensus recorded; Proposals depending on a not-yet-replaced deprecated resource are flagged.
- **FR-30** — Capture new information surfaced in Comments as **grounding traces**, attributed to the originating Comment/Member, linked to the relevant Proposals/spans, recorded.

**§4.11 Session Control & Configuration**
- **FR-35** — View/manage the **Session Config** + related controls from a dedicated per-session surface: reads the same config the convergence math uses (no parallel copy); edits to threshold/budget/window take effect from the **next** Round (current Round pinned); changes recorded as amendments; exposes automation control (FR-36), the input/source set (FR-37), and per-session cost (FR-28).
- **FR-36** — Pause/resume convergence automation (**Clock-Freeze**): while paused, no item is lazy-approved by elapsed time and no Round auto-closes on the backstop, but Members may still comment/vote/open/close/apply; the Opportunity-Exhaustion active-window does not elapse while paused (silence during a pause is never approval); default 2h time-box with auto-resume (resume earlier or extend); pause/resume recorded as append-only facts.
- **FR-37** — Manage the **Input & Source Set**: the Artifact + versions and the acquisition sources the Local Daemon may read; the configured set bounds acquisition (FR-27); re-import creates a new version; source-inherited ACL shown per input and **read-only**; changes recorded.

**§4.12 Onboarding & Instance Setup**
- **FR-38** — First-run **Onboarding** wizard, re-runnable as a **Setup & Health** view: covers instance basics (identity/OIDC, database, signing-key custody), LLM providers, acquisition credentials, host volume mounts, MCP/skills, then a health summary; **infrastructure-only — confers no governance authority** (no implicit admin/owner, D33.f); non-secret config recorded as auditable facts, secrets never in the DAG; additional daemons enroll via a per-machine flow.
- **FR-39** — **LLM provider configuration + non-billable connectivity checks**: keys stored in the **Secret Store** (write-only, never in the DAG); a **non-billable** check (model-list/health endpoint, not a billed completion) reports reachable/unreachable/skipped; tier assignment feeds FR-28; an unreachable provider degrades gracefully (never fabricates).
- **FR-40** — **Acquisition credentials (git auth / PAT)**: stored in the Secret Store, never the DAG; an auth check (authenticated `ls-remote`) reports reachable/unreachable/skipped; access to acquired content remains source-inherited (credentials enable acquisition, never widen access).
- **FR-41** — **Host volume mounts (read-only)** for local document access: explicit read-only allowlist, fail-closed, path-escape guarded; bounded by the daemon capability manifest; selectable into a session Input & Source Set (acquirable only on the intersection); a mount check reports accessibility.
- **FR-42** — **MCP servers & skills registry**: register/configure as versioned instance config (credentials → Secret Store); **v1 registers and surfaces availability; Agent invocation during convergence is a deferred forward-compat seam**; a registered-but-unused server/skill is shown honestly as available, not active; a future tool/skill result is treated as a machine-asserted, sanitized, capability-gated utterance.

**§4.13 Real-Time Collaboration & Presence**
- **FR-46** — **Real-time collaboration & presence**: region-level co-presence with honest decaying states (viewing, active, AI-generating-on-behalf, away, stale/gone); presence + cursor data **ephemeral, never in the DAG**; concurrent edits to the same region resolved with **optimistic concurrency + non-destructive conflict resolution** (the losing edit preserved and shown side-by-side, never silently overwritten); a soft "X is editing here" indicator; pixel-level live cursors deferred to v1.1.

### NonFunctional Requirements

- **NFR-1 — Real-time responsiveness.** Multiplayer comment propagation is soft-real-time (sub-second to few-second acceptable for MVP).
- **NFR-2 — Provenance integrity.** The Provenance DAG is append-only and tamper-evident — a hash-chain plus signed checkpoints with periodic external anchoring (Rekor); no in-place edits/deletes.
- **NFR-3 — Observability.** Convergence state (agreed/disputed/clarifying counts, Weighted Consensus per section) is inspectable at any time.
- **NFR-4 — Determinism of state transitions.** Apply/carry-over/lazy-approve transitions are reproducible from recorded events; replay from the fact ledger is byte-identical and CI-gated; model outputs are replayed from recorded values, never re-invoked.
- **NFR-5 — Graceful degradation.** No silent failure: every dependency degrades visibly with honesty over hallucination; defined degraded behavior + observable user signal per dependency (LLM provider down → no fabricated proposals + banner; MCP unreachable → registered-but-unavailable; mount absent → source unavailable, fail-closed; daemon offline → daemon-offline state, read/comment/vote still work; transport down → reconnecting/offline indicator + buffered reconcile).
- **NFR-6 — Accessibility (regulated-bones).** Keyboard-complete (incl. the DAG canvas pan/zoom/time-scrub); WCAG 2.1 AA contrast on load-bearing text + epistemic-tier badges; `prefers-reduced-motion` honored; ARIA live regions announce projection deltas + presence; epistemic tier and consensus state never encoded by color alone (redundant icon/label/shape); DAG + embedded diagrams carry a text-alternative; enforced by an automated a11y gate = **0 violations on key flows**; generative/async + presence-announcement obligations specified.
- **NFR-7 — Real-time propagation performance.** Comment/vote propagation P95 ≤ 500 ms (P99 ≤ 1 s); vote-result P95 ≤ 750 ms; reconnect catch-up P95 ≤ 2 s. Capacity: ~50 concurrent active editors/session (100 degraded-but-correct), ~100 read-only observers/session, ~500 live connections/server. Latency targets hold **only with correctness counter-metrics**: dropped-event rate < 0.1% and **zero presence leakage into the durable Provenance DAG**.

### Additional Requirements

*Technical requirements from the Architecture (`architecture.md`, D1–D46, Patterns P0–P8) that shape epics/stories. Authority for the "how" is the architecture; these are the implementation-impacting constraints.*

**AR-1 — Starter template / foundation (gates Epic 1, Story 1).** Scaffold a **Dioxus 0.7 fullstack** project on **Axum**, then lift into a **Cargo workspace**. The **first implementation story is the workspace scaffold**: crates `kernel`, `wire`, `domain` (with the reference aggregate + `tests/golden/`), `application` (ports + testkit), `adapters` (feature-gated), `server` (Dioxus SSR + Axum), `web` (WASM), `daemon`, `cli`, plus `clippy.toml` deny-sets, checked-in `.sqlx/` (SQLX_OFFLINE), `xtask`, `migrations/0001_events.sql`, and the D29 golden/determinism CI harness. *This scaffold establishes every determinism and dependency-rule guard before feature work.*

**AR-2 — Verified tech stack (pinned).** Rust 1.96; Dioxus 0.7.x + Axum 0.8.x; tokio 1.51 LTS; PostgreSQL 18 + sqlx (raw, compile-time-checked); `rust_decimal` (fixed-point consensus math); `ed25519-dalek` 2.2 (signed checkpoints); `genai`/`rig` (multi-provider LLM routing); Sigstore Rekor v2 (external anchoring); Tailwind CSS + DESIGN.md tokens + hand-built components (DaisyUI rejected); system-font stacks + self-host webfont seam.

**AR-3 — Determinism substrate (must precede feature work; D1/D3/D11/D13/D29/D30 + Patterns P0–P4).** Append-only fact ledger + deterministic fold (D1); pure `decide(state,cmd)`/`evolve(&mut state,event)` (D30) with reducer-purity lint (P0: `domain` forbids time/rand/fs/net/`serde_json`/float); canonical serialization codec with SHA-256 golden vectors (P1); per-aggregate-stream hash-chain with `prev_hash` preimage (P2); edge-minted IDs/time via `ClockPort`/`RngPort`/`IdPort`, order by per-stream sequence not timestamp (P3); command idempotency `(stream_id, command_id)` with in-transaction dedup + `UNIQUE` (P4); event `schema_version` + read-time upcasters + `reducer_version` (D13); fixed-point numerics, no float in the consensus/constitution path (D11).

**AR-4 — Hexagonal ports & adapters (D18/D31/D32 + naming P6).** Dependency rule `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`, `web = kernel + wire (+ application under ssr)`; enforced by module-boundary lint + CI dep-graph guards (wasm-clean `web`, acyclic adapters↔application). Port inventory: `ModelPort`, `AcquisitionPort` (+filesystem D40), `LedgerWriterPort`/`LedgerReaderPort`, `JobQueuePort`, `KeyStorePort` (+provider keys/PATs D39), `PresenceBusPort`, `AnchoringPort`, `ClockPort`/`RngPort`/`IdPort`, `NotificationPort` (delivery FSM), `AuthorizationPort`, `CapabilityExecutorPort`, `ContentRenderPort` (D35), `HealthProbePort` (D39), `McpClientPort` + `SkillRegistry` (D41, invocation-deferred), `PresencePort`/`ChangeFeedPort`/`DeliveryFaultPort` (D45), `CriticPort` (deferred-agent seam), `PromptStorePort`. Each stateful port carries an **anti-vacuous conformance suite** (D32): required adversarial scenarios, mutation-tested suite, and a third cassette/fault adapter; narrowed mocks tagged and disqualified where the full contract is required.

**AR-5 — Kernel / Constitution separation (D33 + D6, the #1 boundary).** Constitution-as-data: a pure **total, non-Turing-complete interpreter**; SHAPE = closed tagged enums (code), PARAMETER = `Decimal` data; `RoundOpened` pins a self-contained `PolicySlice` + full decision rule (D6/D44); Rekor-anchored `ConstitutionGenesis`/`ConstitutionAmended` events; folded-hash == pinned-hash self-check (poison/halt on mismatch). **v1 ships the seam, not the governance process** (dwell filter / doom-loop governor / anti-capture telemetry deferred). Bootstrap (D33.f): `constitution-0` labeled `FOUNDER-POSITED, UNRATIFIED`, provisional mode until first ratification; **no implicit owner/admin role anywhere** in the data model.

**AR-6 — Async work, projections, identity, key custody (D19/D20/D22/D23/D24/D14).** Async agent work = `JobQueuePort` + Postgres `SELECT … FOR UPDATE SKIP LOCKED` (clarification/convergence as durable jobs). Projections rebuildable not migrated (drop → rebuild → byte-identical, D20). Authorization = `AuthorizationPort` from recorded ACL-snapshot facts + Postgres RLS defense-in-depth (D22). Identity = BYO-OIDC (+ Authelia/Keycloak companion for self-host), per-device daemon credential (D23). Key custody behind `KeyStorePort` (OS-keyring / age-encrypted / KMS) for signing + per-subject shred keys; crypto-shredding reconciles append-only immutability with GDPR erasure (D14).

**AR-7 — Transport & real-time (D5/D25/D26/D45/D46).** Browser↔server = Dioxus server functions (typed RPC) + **SSE (down) + POST (up)** over HTTP/2; reconnect via `Last-Event-ID` (event store **is** the replay buffer); the `wire` SSE envelope is a tagged union `DurableFrame{event_id:seq}` (sets `id:`) vs `EphemeralFrame{Presence|GenerationToken|ConflictNotice}` (no `id:`). Daemon↔server = persistent WebSocket dial-out, typed capability-id, at-least-once + command-id idempotency (unchanged credential-less thin worker). Inter-instance change bus = Postgres `LISTEN/NOTIFY` (id-only doorbell + Last-Event-ID pull + seq-reconcile backstop). Block-level **optimistic concurrency** (expected-version → 409 → client rebase), explicitly **not CRDT**; non-destructive conflict; `ContentBuffer` snapshot-at-commit seam keeps CRDT a v2 drop-in. **Invariant: ephemeral presence/cursor never enters a durable table / the DAG.**

**AR-8 — Packaging & deployment (D27).** Single **server binary** (Dioxus SSR + Axum + WS hub + Postgres job workers + orchestrator) + docker-compose (server + Postgres 18 + companion OIDC); daemons install on in-boundary machines; commercial = same image + managed Postgres + KMS. **Per-binary builds** (`cargo build -p server`/`-p daemon`/`-p cli`) — never `--workspace` (feature unification would link every adapter). The self-host installer is not an authority.

**AR-9 — Migrations & data boundaries (D1/D20 + project structure).** `migrations/NNNN_name.sql` sequential: `0001_events` (append-only ledger + hash-chain), `0002_projections` (disposable cache), `0003_processed_commands` (idempotency), `0004_constitution`, `0005_notify` (delivery receipts), `0006_cost`, `0007_access` (ACL snapshot facts), `0008_session_control` (pause/resume + source set), `0009_instance_config` (onboarding NON-SECRET config), `0010_convergence_governance` (region lineage + maturity/consensus projections), `0011_presence` (UNLOGGED ephemeral, explicitly outside the durable store, never hash-chained). `events` is the only source of truth; projections are disposable; sensitive context crosses a boundary only post-redaction.

**AR-10 — CI determinism & chaos battery (D29/D32 + P7).** `clippy.toml` deny-sets (time/rand/fs/net/float/unwrap/panic; `serde_json` banned in `domain`); golden vectors (canonical bytes + digests, mutation-gated); two dep-graph guards; per-binary release builds. Risk-scored battery (each mutation-gated against vacuous green): Postgres SSI conflict → re-decide; ModelPort provider-failure cassette (disconnect/429/truncation/malformed/filter/retry-dup); constitution folded==pinned + interpreter determinism + static admissibility validator; conformance-suite mutation meta-gate; NotificationPort delivery-confirmation chaos (no false auto-approve); replay panic-adapter; `golden_consensus_log` (8 single-event mutations); `realtime_truth_harness` (ephemeral-leak canary, `last_event_id_gap_free`, convergence-under-loss, NOTIFY-missed-recovery, mid-token-no-commit).

**AR-11 — Effect model & redaction (D18/D34/D14).** Effectful flows are explicit process-manager sagas `react(event) -> Vec<Command>` (LLM call, clarification, convergence, generation, session_director); the LLM call is a port (`ModelPort`) — orchestration + context assembly + **D14 redaction run server-side**, the daemon is a thin worker that calls the provider with the given bytes verbatim and returns a frozen machine-asserted utterance (D2); **replay re-reads the recorded utterance, never re-calls the model** (panic-adapter enforced). Redaction is a deterministic pure transform run before append; raw secrets never enter any event.

**AR-12 — Deferred seams that ship in v1 (additive-later, no rewrite).** The following are **seam-only in v1** and must be wired so activation is purely additive: `CriticPort` empty impl (Devil's Advocate / Refuter); `McpClientPort` + `SkillRegistry` registration-only (invocation deferred); `AutoPolicy` region-maturity cause variant (auto-inference producer deferred); the Constitution governance/authority layer (D33.c–g); the minimal `session_director` lifecycle driver (autonomous Session Master deferred); `ContentBuffer` CRDT-ready seam; daemon-side digestion topology; multi-node presence fan-out; OTel export; upcaster machinery (the `schema_version` field ships now, the machinery on first real migration).

### UX Design Requirements

*First-class requirements extracted from the UX spines (`EXPERIENCE.md` behavioral contract + `DESIGN.md` visual contract). The spines win on conflict with any mock. Each is specific enough to generate a story with testable ACs. Authority for visual/contrast targets = DESIGN.md; authority for behavior/states/a11y = EXPERIENCE.md.*

**Foundation — tokens, theming, rendering**
- **UX-DR1** — **Design-token system.** Implement the DESIGN.md tokens (full color palette with light+dark registers, typography scale, 4px spacing scale, rounded scale) as the single source of truth via Tailwind config / CSS custom properties; every component reads tokens, never raw hex.
- **UX-DR2** — **Two registers, one identity.** Light (cream editorial) + Dark (slate workbench) are token-driven re-skins of one identity; system-font stacks (serif document hero, `system-ui` chrome, mono code) with a self-host webfont seam; depth via tonal layering first, shadow second; `elevation never implies trust`.
- **UX-DR32** — **One renderer, three surfaces (Shared Renderer UI; FR-34).** The same markdown + diagram pipeline drives document body, proposal/variant cards, and comment-cards; comments are first-class rich markdown with a markdown toolbar + **Write/Preview** tabs; server-side render → sanitized HTML + static SVG, then hydrate (no client script exec); fidelity targets — serif body within the 64ch measure, syntax-highlighted code, editorial tables, inline+display math (KaTeX-class), captioned mermaid-class diagrams.

**Layout & information architecture**
- **UX-DR22** — **3-view workspace shell.** Desktop 4-column: left outline rail (~212px) · document column (hero, capped at the 64ch reading measure) · Consensus Rail (~14px) · right Convergence panel (~332px); the **Provenance DAG is a toggled first-class third view**; a `Clean ⇄ Work` density toggle.
- **UX-DR23** — **Dashboard / Session list (home).** Entry model = enter a session (never single-session-direct); each row shows section progress, ratified count, cost fact, "awaiting you", and a `⏸ Paused` marker when automation is clock-frozen.
- **UX-DR24** — **Notifications inbox + "While You Slept" recap.** Per-member "items awaiting *your* response", with a **confirmed Delivery Receipt** shown distinct from online presence (two columns); the recap groups three honest buckets — what your input became / what was decided while away (passed-without-objection or *held*) / what now awaits you.
- **UX-DR25** — **Session Control & Config view.** A per-session operations console (not governance) grouping four concerns — convergence rules (apply-next-round), automation pause/resume (clock-freeze), Inputs & Sources, cost & models.
- **UX-DR26** — **Onboarding / Setup & Health view.** Operator wizard (instance basics → providers → credentials → mounts → MCP/skills → health), re-runnable as a live Setup & Health view; opens by stating setup confers **no governance authority**; honest probes throughout.
- **UX-DR28** — **Responsive collapse.** Desktop 4-col; tablet → Convergence panel becomes an overlay sheet, Consensus Rail thins, rail collapses to a launcher; mobile → **document-first** with Convergence/DAG/inbox as full-screen sheets from a bottom action bar; modal/sheet stacks one level deep, never two.

**Components (hand-built Dioxus on tokens — DESIGN.md `components`)**
- **UX-DR3** — **comment-card** — first-class rich-markdown object; Write/Preview composer with markdown toolbar; the Clarification Agent reply is a *machine utterance* (neutral `◇`, `machine-asserted` badge, never trust-teal).
- **UX-DR4** — **proposal-card / Variant card** — mandatory anatomy: ≥1 grounding trace ("Grounded · N sources") + causal chain ("Mina's comment caused this") + epistemic badge + dual consensus bar + vote row; lock-intent (locked = immutable, edit spawns a new proposal); conflicts surface as grounded Variant cards with pairwise compare; **a proposal that cannot show grounding does not render** (becomes silence).
- **UX-DR5** — **epistemic-badge** — 4-tier stamp `{human-verified, actively-approved, lazy-passed, machine-asserted}`; demotion is by **SHAPE** (only `machine-asserted` is dashed-on-inset; verified/lazy carry solid borders); **all four tiers AA-legible**; the badge is **always-on and lens-independent**.
- **UX-DR6** — **vote-token + dual bar** — round spendable token, visible/enforced/per-Round-resetting budget; dual bar shows naive (neutral grey-blue) vs weighted (caution amber) with an explicit divergence note.
- **UX-DR7** — **consensus-rail-segment** — 6px×~64px per-section segments stacked into the peripheral focus-finder; ramp colors + 1px hairline dividers + markers (`!` conflict, `▲` fragile, `◷` awaiting-you); dark glow; click → scroll to section.
- **UX-DR8** — **lens-toggle** — the Convergence Lens (Trust / Provenance / Activity), a non-destructive overlay (`1`/`2`/`3`) applied across document, panel, and DAG; changes emphasis, never whether a tier is shown.
- **UX-DR9** — **dag-node + DAG canvas (third view)** — decision-archaeology graph; **every AI-derived node carries its epistemic tier as an always-on stamp**; keyboard-operable (arrow-pan, `+`/`-` zoom, `f` fit, node-focus traversal, focusable time-scrubber slider with `aria-valuetext`); carries a navigable-list text alternative with per-entry tier.
- **UX-DR10** — **automation-toggle** — convergence-automation pause/resume + paused indicator; deliberately **hueless held-state** (`⏸` icon + label + mono countdown on neutral inset), never trust-teal ("good") or conflict-red ("error").
- **UX-DR11** — **config-control** — inline Session Config knobs (threshold / lazy-consensus window / vote budget); each carries the load-bearing helper **"applies next round — this round is locked"** (`ink-soft`, never `ink-faint`); commits quietly, recorded as a DAG amendment.
- **UX-DR12** — **setup-stepper** — onboarding progress by **weight, not hue** (done `✓` neutral / current full-weight / upcoming faint); no success-green; "plumbing, not an achievement".
- **UX-DR13** — **health-check-row** — infra status off the epistemic palette: `✓ reachable` is a **neutral mark, never trust-teal**; `✗ unreachable` warm-brick; `○ skipped` faint; icon + word always paired; mono `checked HH:MM` timestamp.
- **UX-DR14** — **secret-field** — write-only credential input; **never renders a stored secret** (not even a masked echo) — shows only "set · stored in the secret store" + replace affordance; `value-rendered: never`.
- **UX-DR15** — **prompt-card** — the comment-as-prompt request frame: dashed request border, hueless `✦` intent glyph, intent copy; visibly *not* a normal comment and **never** trust-teal; produces a block carrying the provenance-pill + machine-asserted badge.
- **UX-DR16** — **provenance-pill** — "✦ AI draft · from {name}'s prompt"; **hueless by contract** (never trust-teal, never an identity-hue); `✦` decorative (`aria-hidden`), text is the accessible name; a cross-surface anchor linking the prompt-comment ↔ the DAG node.
- **UX-DR17** — **presence-chip** — separates **WHO** (identity-hue on the avatar/monogram only) from **WHAT** (non-color glyph + label: `◎` viewing · `✎` active · `✦` AI-generating (hueless) · `☾` away · `◌` stale-gone); confidence-decay opacity ramp (present→away→stale-gone), stale rendered as dashed "last active …" (never solid/fresh); the AI-generating chip morphs into the provenance-pill on completion; identity always carries a name in text.
- **UX-DR18** — **region-maturity / Ratify** — cold (plain reading surface, direct edits) / settled (distinct treatment + `◷` "lock this in?" invite, routes changes to change-proposal→vote) / ratified (calm earned **trust-teal `✓ Ratified` seal** — the one legitimate use of teal); **invite, don't auto-flip**.
- **UX-DR19** — **reconciliation card** — non-blocking optimistic-concurrency resolver ("A newer version exists — your version / their version / merge"); the member's text is **never silently lost**; a presence soft-lock ("X is editing here") prevents most collisions; framed as a convergence moment, not an error.
- **UX-DR20** — **orphan tray** — when a comment's W3C anchor fails to rebase it moves to the tray with its original quote; member re-anchors or resolves; **never silently dropped**.
- **UX-DR21** — **focus state** — every interactive element renders a `{focus-ring}` **2px outline + 2px offset** when focus-visible (≥3:1 vs adjacent surfaces); the default browser outline is never relied upon.

**Cross-cutting behavior, voice, accessibility**
- **UX-DR27** — **Command palette (`⌘K`) + keyboard interaction primitives.** `c` comment, `v` convergence/vote, `⌘↵` apply, `g d`/`g e`/`g i`/`g h`/`g ,`/`g s` navigation, `j`/`k` outline, `a`/`o` approve/object, lens `1`/`2`/`3`, and the keyboard-complete DAG controls; keyboard is the center of gravity, mouse is parity.
- **UX-DR29** — **Honest state treatments (server-projection-only; D5/D26).** Optimistic comment (reconcile by `command_id`, marks retrying not lost) · authoritative body (never optimistic) · `applying` state · **silence-by-design** empty state ("Won't guess — add evidence to unblock") · fragile/pseudo-consensus flag · lazy-passed honest badge ("Passed without objection · delivered 03:14") · SSI transient retry · graceful-degradation banner · automation-paused indicator (`⏸ resumes …`) · cost-ceiling pause · connection-loss "Reconnecting — showing last synced state" (read-only until resync) · ACL-hidden = **simply absent** (no "you don't have access" teaser wall).
- **UX-DR30** — **Microcopy voice.** Calm, honest, evidence-first — the EXPERIENCE Voice & Tone Do/Don't table is **contractual** (e.g. "Grounded in 2 sources" not "Verified ✓"; "Passed without objection · delivered 03:14" not "Approved by the team"; "Auto-convergence paused — nothing will lazy-pass until you resume" not "Paused").
- **UX-DR31** — **Accessibility Floor (implements NFR-6).** Keyboard-complete (every action incl. DAG); always-visible focus; focus order = reading order, `Esc` closes topmost, overlays contain-then-restore focus, view-switch lands focus on the new primary heading; color never the only signal (tier/consensus pair color with icon+label); `prefers-reduced-motion` (no glow pulse, scrub steps discretely); ARIA live regions (incoming comments/proposals polite; applying→applied; vote-budget; silence/degradation; orphan-tray + SSI retry assertive); Delivery-Receipt-vs-presence in text; presence-announcement floor (capability-changing transitions only — join/leave polite, conflict assertive, cursor/viewing silent); AI-generation announced + focus-managed; DAG text-alternative with per-entry tier; secret fields labeled write-only; health status by icon+text.
- **UX-DR33** — **Epistemic & Trust UI patterns (the differentiator).** Always-on, lens-independent tier badges on all AI-derived/applied content (incl. DAG nodes and the Clarification Agent's in-thread reply); source-grounding trace + causal chain on every proposal; silence-is-a-feature; ignored-warning recorded **visibly** but never blocking; decision-archaeology reachable from the applied paragraph; grounding-decay surfaced (stale certainty = fabricated certainty); blast-radius + epistemic-debt surfaced **at the moment of voting/signing**, not only after the fact.

### FR Coverage Map

*Every FR maps to an owning epic. Three FRs deliberately span two epics (mechanism vs. consumption), noted inline.*

| FR | Epic | Coverage |
|---|---|---|
| FR-1 | E1 | Import a BMAD output as an Artifact (via `AcquisitionPort` + trivial local adapter) |
| FR-2 | E1 | Anchor comments to spans; stable W3C anchor identity (seam for orphan-tray) |
| FR-3 | E3 | Real-time multiplayer (SSE projection) |
| FR-4 | E5 | Detect ambiguous comments |
| FR-5 | E5 | Iterative async clarification |
| FR-6 | E5 | Infer & present Blast Radius before any change |
| FR-7 | E6 | Open & collect a Convergence Round |
| FR-8 | E6 | Source-grounded, intent-faithful Change Proposals (ungroundable = silence) |
| FR-9 | E6 | Lock approved author intent |
| FR-10 | E6 | Detect conflicts |
| FR-11 | E6 | Generate grounded Variants |
| FR-12 | E6 | Fact-grounded mediation |
| FR-13 | E7 | Vote on Change Proposals |
| FR-14 | E7 | Pairwise vote on Variants |
| FR-15 | E7 | Finite Vote Budget |
| FR-16 | E8 | Weighted-consensus fragility signal + deferred weighting seam |
| FR-17 | E7 | Partial convergence — apply agreed / carry disputed |
| FR-18 | E8 | Opportunity-based Lazy Consensus |
| FR-19 | E8 | Reopen for localized re-divergence |
| FR-20 | E1 | Immutable event recording (Provenance DAG substrate) |
| FR-21 | E10 | Decision-archaeology traversal (DAG canvas) |
| FR-22 | E10 | Ignored-warning records |
| FR-23 | E5 | Relevance-scoped context (Context Curator) |
| FR-24 | E5 | Individual/shared boundary as permission boundary |
| FR-25 | E1 | BMAD Adapter import |
| FR-26 | E3 | Source-inherited access boundaries (ACL-hidden = absent) |
| FR-27 | E5 | Context acquisition via Local Daemon |
| FR-28 | E5 | Intelligence-tiered model routing + cost-as-facts |
| FR-29 | **E6 + E9** | E6 = grounding *verify*-predicate (trust contract); E9 = *deprecate→replace-via-consensus* lifecycle |
| FR-30 | E9 | Capture comment-surfaced info as grounding traces *(corrected from a round-2 misread as "proposal-staleness")* |
| FR-31 | E10 | Preserve & export the Provenance DAG |
| FR-32 | E7 | Section Ratification + Document Milestone (6a closes at *ratify*) |
| FR-33 | **E3 + E8** | E3 = NotificationPort + DeliveryFault + delivery-receipt **infra**; E8 = lazy-consensus **consumption** of confirmed receipts |
| FR-34 | E1 | Shared Renderer — rich-markdown/diagram, sanitized |
| FR-35 | E11 | View/manage Session Config (apply-next-round) |
| FR-36 | **E8 + E11** | E8 = clock-freeze **mechanism** (kill-switch beside lazy consensus); E11 = the control-surface **view** |
| FR-37 | E11 | Manage the Input & Source Set |
| FR-38 | E4 | First-run Onboarding / re-runnable Setup & Health |
| FR-39 | E4 | LLM provider config + non-billable checks |
| FR-40 | E4 | Acquisition credentials (git / PAT) |
| FR-41 | E4 | Read-only host volume mounts |
| FR-42 | E4 | MCP servers & skills registry (invocation-deferred seam) |
| FR-43 | E5 | Comment-as-prompt generation (consumes the maturity seam read-only) |
| FR-44 | E8 | Region maturity & ratification (the maturity-seam **writer**) |
| FR-45 | E7 | Convergence decision rule (consent / reasoned-objection) |
| FR-46 | E3 | Real-time collaboration & presence; non-destructive conflict |

**NFR placement:** NFR-2/3/4 anchor in E1 (+ NFR-2 export integrity in E10); NFR-1/7 in E3; NFR-5 in E4 (+ cross-cutting); **NFR-6 accessibility enforced per-epic, floor + 0-violation CI gate set in E1.**

## Epic List

*Structure reconciled via a two-round `bmad-party-mode` adversarial review (John, Winston, Amelia, Murat, Sally), 2026-06-22. The convergence loop is treated as a thin **trust loop** (badge → proposal → consent → apply → ratify → receipt → undo) proved as early as possible, with every trust-protection shipping in the same epic as the risk it neutralizes.*

### Epic 1: Foundation — Determinism Spine & the Recorded Document
A Member imports a BMAD artifact, reads it as a typeset, sanitized rich-markdown document from a session-list home, anchors a comment to a span, and the import + comment are recorded immutably in the hash-chained, byte-identically-replayable ledger. This walking skeleton pierces every layer of the dependency rule and stands up the non-negotiable substrate before any feature: the **fail-closed CI gate registry** + anti-vacuous conformance harness, pure `decide`/`evolve`, canonical codec + golden vectors, `ClockPort`/`RngPort`/`IdPort`, the Shared Renderer (D35), and the 3-view workspace shell. It also **reserves the seams later epics depend on**: ContentBuffer block/version, Source-with-ACL, `IdentityPort` (stub), the constitution-as-data event seam, stable comment-anchor identity, the DAG-lens slot, and the wire-envelope provenance/cost/source-capability fields ("capture-early, enforce-late").
**FRs covered:** FR-1, FR-2, FR-20, FR-25, FR-34

### Epic 2: Constitution Interpreter
The pure-domain policy engine every later decision reads: a total, non-Turing-complete interpreter that folds `ConstitutionAmended` events into a `PolicySlice`, with the `folded == pinned` self-check run against a real instance (not just Epic 1's machinery). Ships the D33 seam — constitution-as-data, SHAPE enums, `RoundOpened.policy_slice`, Rekor-anchored Genesis/Amended events — with the governance/meta-convergence *process* deferred. Floated early because its golden self-check is its own consumer-independent proof, and FR-45 eligibility/weighting (E7) reads it. *(**Intentional substrate epic — no direct user-facing FR by design, not a coverage gap** (readiness review 2026-06-22, John + Winston + Murat): its outcomes surface through the FRs of the epics that consume it — FR-16/FR-45 (E7/E8 consensus + eligibility) and FR-35 (E11 Session Config). A thin user-facing "rules viewer" was **considered and declined**: bolting a feature onto pure substrate to satisfy a traceability checkbox would be a false requirement that inverts the dependency and metastasizes its own tests/UX. The honest move is to document the design choice — which this is. Kept standalone per architect recommendation.)*
**FRs covered:** none numbered — **substrate by design** (realizes D33; underpins FR-16/FR-35/FR-45, surfaced via E7/E8/E11)

### Epic 3: Live Multiplayer, Presence, Access & Delivery
Make the canvas live and shared: real-time projection over SSE+POST, honest decaying presence, block-level optimistic concurrency with non-destructive conflict resolution + the orphan tray, and source-inherited access (ACL-hidden content is simply absent — no teaser wall). Also builds the **delivery substrate once, here** — `NotificationPort` + `DeliveryFaultPort` + fault adapter + the append-only Delivery Receipt + the notifications inbox / "While You Slept" shell — so the later "silence ≠ yes" (E8) and frozen-window (E11) suppression gates share one fault-injection seam.
**FRs covered:** FR-3, FR-26, FR-46, FR-33 *(delivery infra; consumed by E8)*

### Epic 4: Instance Onboarding & Setup
An operator initializes the instance and can re-run it as a live Setup & Health view: LLM providers + non-billable connectivity checks, git/PAT credentials, read-only host mounts, and the MCP/skills registry — infrastructure-only, conferring **no governance authority**, with all secrets in the Secret Store and never the ledger. Stands up `KeyStorePort`, `HealthProbePort`, `McpClientPort`/`SkillRegistry` (registered with a *refuses-to-invoke* test, invocation deferred), the filesystem `AcquisitionPort`, and OIDC as the real adapter behind Epic 1's `IdentityPort` seam. Precondition for the model-driven epics.
**FRs covered:** FR-38, FR-39, FR-40, FR-41, FR-42

### Epic 5: Model-Saga, Async Clarification & Generation
The system's first AI behaviors, on a proven LLM substrate. **5a (substrate, no standalone demo):** `ModelPort` + `JobQueuePort` + daemon dial-out + redaction — with the "no-secret-reaches-the-ledger" **redaction canary as story 1, a gate-1 blocker.** **5b (features):** the Async Clarification Loop (detect ambiguity → iteratively clarify → infer Blast Radius) and Comment-as-Prompt Generation (`@ai`/`/draft` → hueless AI-draft, consuming the maturity seam read-only), both fed by the Context Curator + tiered acquisition/routing with cost recorded as facts. The **epistemic-badge and provenance-pill land here** — the moment any AI content first appears, it carries its tier and lineage.
**FRs covered:** FR-4, FR-5, FR-6, FR-23, FR-24, FR-27, FR-28, FR-43

### Epic 6: Batch Convergence — Proposals, Variants, Mediation & Grounding-Verify
The Synthesizer turns a Round of clarified comments into concrete, **source-grounded, intent-faithful Change Proposals** (a proposal that cannot show its grounding does not render — visible silence), lets the originating Member lock intent, surfaces conflicts as grounded Variants for pairwise comparison, and mediates with fact-grounded references. The **grounding *verify*-predicate (FR-29-verify) ships here** beside the trust contract it guards — a proposal's grounding is checked where it is claimed, never trust-laundered into a later epic.
**FRs covered:** FR-7, FR-8, FR-9, FR-10, FR-11, FR-12, FR-29 *(verify-predicate)*

### Epic 7: Close-the-Loop — Voting, Consent & Ratification
**The thesis-proof epic.** A real team votes on proposals and pairwise variants from a finite budget, the **consent / reasoned-objection** rule decides (`decide()` as a pure fold over a pinned `RoundOpened`, 1p1v in v1), agreed changes apply while disputes carry over, and a contested region reaches an explicit `RegionRatified` — a *changed, ratified* document in the ledger. **Zero wall-clock, fully replayable** (no silence-as-consent path exists yet, so auto-converge-on-non-consent is structurally impossible here); gated by `golden_consensus_log` + the SSI conflict→re-decide contract, with a CI assertion that the 7-path reads no clock.
**FRs covered:** FR-13, FR-14, FR-15, FR-45, FR-17, FR-32

### Epic 8: Sophistication & Timing — Lazy Consensus, Weighting & Region Maturity
Convergence for distributed async teams, where each new risk ships **beside its mitigation**: opportunity-based Lazy Consensus (silence as consent only after a confirmed Delivery Receipt + elapsed window) arrives **together with its clock-freeze kill-switch** (FR-36 mechanism); the weighted-consensus fragility signal; region maturity with stable `RegionId` across split/merge (the maturity-seam **writer**, consumed read-only by E5 generation); and localized reopen. The "silence ≠ yes" delivery-confirmation chaos gate (sharing E3's `DeliveryFaultPort`) and a differential positive control gate the epic; every auto-advance routes through the `AutoPolicy` seam, default-off.
**FRs covered:** FR-16, FR-18, FR-36 *(mechanism)*, FR-44, FR-19 *(consumes FR-33)*

### Epic 9: Grounding Lifecycle
Keep the evidence base honest over time: a Member can flag a grounding resource deprecated — which **requires proposing a replacement the team agrees to** (reusing the E7 consensus mechanism) — and information surfaced in discussion is promoted to attributed grounding traces linked to the proposals it supports. Builds on E6's verify-predicate and E7's consensus.
**FRs covered:** FR-29 *(deprecate→replace lifecycle)*, FR-30

### Epic 10: Provenance DAG — Archaeology, Warnings & Export
The first-class third view and the Tier-1 moat: the keyboard-complete Provenance DAG canvas (pan/zoom/time-scrub) for multi-hop **decision archaeology** ("git blame for decisions"), the visible-but-non-blocking ignored-warning record, and tamper-evident audit export. The canvas lands late by design, but lineage has been **captured at creation since E5** and single-hop receipts since E6/E7, so this renders a full cathedral over already-recorded data, never an empty one.
**FRs covered:** FR-21, FR-22, FR-31

### Epic 11: Session Control & Configuration
The per-session operations console: edit the Session Config with honest **"applies next round — this round is locked"** semantics (recorded as DAG amendments), surface and steer the convergence-automation pause/resume that E8 implements, manage the Input & Source Set (inherited ACL shown read-only), and show cost & models as facts with an optional per-Round cost ceiling. The frozen-window differential control (sharing E3's fault seam) gates here. An operations console, never a governance console.
**FRs covered:** FR-35, FR-37 *(surfaces FR-36)*

---

### Epic Design Notes (party-mode reconciled, 2026-06-22)

**Cross-cutting decisions story authoring must inherit:**
- **Seams reserved in Epic 1 (capture-early / enforce-late):** ContentBuffer block+version, Source-with-ACL entity, `IdentityPort` (OIDC swaps in at E4), stable comment-anchor identity, constitution-as-data event seam, DAG-lens slot in the shell, and wire-envelope **provenance/causation + cost + source-capability fields** (so E10/E11 are features, not migrations).
- **Notification payload is data-driven** (kind + structured body), defined once in E3 — never a per-feature enum that re-opens the port across E3/E8/E11.
- **Fail-closed CI gate registry (E1):** every D29 gate enumerated `REQUIRED`/`pending:<epic>`; CI reds if an epic completes without flipping its entry to implemented + mutation-tested. The conformance mutation meta-gate must red on any port lacking a registered, mutation-tested suite.
- **"Nothing-happened" suppression gates require a differential positive control:** prove the window/round *does* pass without the fault/freeze, then *does not* with it. Applies to E8 "silence ≠ yes" and E11 frozen-window.
- **Murat's two conditional ACs:** (a) a 7b→5b **schema-conformance back-edge** — FR-44's real `RegionRatified` output must be byte-compatible with E5's golden synthetic-ratified-region fixture; (b) a shared **`delivery_fault_seam_shared`** D29 entry whose mutation reds *both* E8 and E11.
- **Redaction canary** = E5 story 1, a gate-1 blocker, pinned in sprint-status.
- **ModelPort cassette format is stream-native** from E5 so E7/generation streaming extends rather than rebuilds.
- **Kill-switch before autonomy:** no autonomous/lazy behavior ships before its pause control (FR-36 rides with FR-18 in E8).
- **Deferred-but-wired seams (activate-later, additive):** `CriticPort` (declare-with-stub at first need), MCP/skill invocation (E4 registers, inert), `AutoPolicy` maturity auto-inference (E8 ships the cause variant, producer deferred), CRDT behind `ContentBuffer`, daemon-side digestion, multi-node presence, OTel export.
- **Library-adoption fold (codex-rs + rustain, 2026-06-22; architecture D47/D48 + "Library-Adoption Reconciliation").** Two already-decided adoption plans land **additively, daemon-side, behind ports, OFF the replay path** (D1/D3/D13/D29): the codex **sandbox Extract** (`codex-linux-sandbox`+`codex-sandboxing`+`codex-process-hardening` → `adapters/sandbox` behind the **one new built port `CapabilitySandboxPort`**, rama-free per D47/ADR-A) + the **ADR-B (D48) closed typed allowlist** authorizer (`match`, REQUIRED by D33 — no DSL); the codex `model-provider-info` **catalog** + leaves (`keyring-store`, `process-hardening`); and the **rustain `StreamingProvider` vendor-and-wrap** into `adapters/llm` behind the **EXISTING `ModelPort`** (no new port; reqwest 0.12 — no version conflict). **Guardrail:** IdeaPot owns the D2 bundle canonical value-object in `domain`; vendored types stay adapter-internal (never define canonical bytes). `EgressProxyPort` = v2 seam note only. Third-party LICENSE/NOTICE (codex Apache-2.0 + rustain MIT) + a `license_header_notice` CI gate ride in the 1.1b registry. **Forward-only flow is unchanged** (the one new story, 5.3b, depends only on earlier 4.5 + 5.3).

**Dependency flow (forward-only):** E1 → E2 → E3 → E4 → E5 → E6 → E7 → E8 → E9, with E10 (DAG view) reading data recorded since E1/E5 and E11 (session control) surfacing E8's mechanism. No epic requires a later epic to function.

### Story-Level Refinements (party-mode story review, 2026-06-22)

A second party-mode pass (Amelia, Murat, Sally, John) over all 57 stories produced these cross-cutting rules. They are applied throughout the story bodies below; collected here so story authoring/dev inherit them as global discipline:

- **Gate-registry membership (Murat's spine).** Every gate-bearing story's gate is a **non-`pending` entry in the Story-1.1b fail-closed registry**; the dep-graph guard **reds if a declared gate is absent or left `pending` past its epic**. Highest-exposure cross-epic gates explicitly registered: `delivery_fault_seam_shared` (3.5), the 5.7↔8.1b region-fixture back-edge, the redaction canary (5.1a), the ledger-scan no-secret canary (4.2), the third-party `license_header_notice` gate (1.1a — codex Apache-2.0 + rustain MIT vendoring, D47/D48 fold), the **`freeze_before_autonomy`** build-order gate (8.2 — fail-closed `unknown freeze-state == FROZEN`; reds if a self-advancing timer resolves without the freeze seam — kill-switch before autonomy, readiness review 2026-06-22), and the **`TRACE-FWD[5.6→6.x→9.2]`** clarification-promotion edge (verified in 6.2/9.2, **not** an E5 gate — the refit of Story 5.6 AC4).
- **Differential positive control for every suppression gate.** Any "nothing-happened" gate must prove the behavior **happens without** the fault/freeze and **does not happen with** it. Applies to: 4.6 refuses-to-invoke (twin: invoke-when-eligible), 5.1 replay-never-re-calls (twin: record-arm-witnesses-a-call), 8.2 silence≠yes + frozen-window-doesn't-elapse, 8.3 float-deny (twin: inject-float), 11.2 frozen-window. Canary gates (3.2 leak, 4.2 ledger-scan, 5.1a redaction) must be caught **by the canary itself**, not a separate test.
- **Born-early seams (no late retrofit).** `region_routing` ships as a single-target/always-allow stub in **3.3** (consumed by 5.7/6.x; **8.1a** flips it to multi-region maturity dispatch — distinct from `model_routing`, 5.4). The `clock.freeze()`/`frozen_window()` primitive ships in **1.3b** (consumed by 7.3 `ClockPort=0`, 8.2 freeze, 11.2 frozen-window — one primitive, one shared fixture). The wire seams land **with their first consumer** (W3C-anchor→1.9, constitution-data→2.1, Source-ACL→3.4, ContentBuffer→3.3) — **not** front-loaded into a no-value "define-all-ports" story; only the envelope + reserved provenance/cost/source-cap fields stay in E1 (1.5a). **Exception — `IdentityPort` seam + dev-stub principal stays in E1 (1.5a)** because Story 3.4 (E3) consumes it; only the **real OIDC adapter** is E4 (4.1).
- **Command-palette DoD (UX-DR27).** Every story that adds a primary action registers its shortcut + palette entry as part of Definition of Done (`c`→1.9, `v`→7.1, `a`/`o`→7.x/8.2, `g d` + lens `1-2-3`→10.1, etc.).
- **Epistemic-badge render-contract (UX-DR5).** The badge is a **render-time property of the Shared Renderer provenance contract (1.6)** — AI content cannot render without it; downstream stories that show AI content (5.6, 6.2, 7.5, 10.1) carry a one-line reuse-AC, never a re-implementation.
- **Component-extension note.** Later stories **extend** an earlier component, never rebuild it: vote-token/dual-bar (7.1/7.2 → 8.3), lens-toggle (6.x → 10.1), consensus-rail (7.4 → 8.3), region-maturity/ratify seal (7.5 → 8.1).
- **Recorded risk — late behavioral learning (John & Sally, unanimous; NOT actioned per user ruling).** The convergence thesis (trust-retention + import→Ratified) first fully closes at **Story 7.5** (~Epic 7). Seam-reservation buys down *rework* risk, not *learning* risk. The panel recommended an early cassette-backed single-team **Thesis Tracer** (1.8→5.6→6.2→7.3→7.4→7.5). **User ruling 2026-06-22: keep the feature-complete order; the tracer is not inserted.** Mitigations that *were* adopted: the trust loop is made to **close inside Epic 7** (narrow per-apply undo + receipt-at-apply in 7.5), and SM-2 instrumentation + a minimal export are bound to 7.5.

---

## Epic 1: Foundation — Determinism Spine & the Recorded Document

A Member imports a BMAD artifact, reads it as a typeset, sanitized rich-markdown document from a session-list home, anchors a comment to a span, and the import + comment are recorded immutably in the hash-chained, byte-identically-replayable ledger. This walking skeleton pierces every layer of the dependency rule and stands up the non-negotiable determinism substrate, the fail-closed CI gate registry, the Shared Renderer, and the 3-view shell — while reserving the seams later epics depend on.

**FRs:** FR-1, FR-2, FR-20, FR-25, FR-34 · **NFRs:** NFR-2, NFR-3, NFR-4 (substrate); NFR-6 floor · **UX-DR:** 1, 2, 3, 21, 22, 23, 27 (palette skeleton), 29 (generic states), 30, 31, 32

### Story 1.1a: Workspace scaffold, determinism lints & the layering tracer

As a platform engineer,
I want the Cargo workspace, determinism lints, dependency-rule CI guards, and a tracer that pierces every layer,
So that the layering and determinism guards are proven to compose before any feature line is written.

**Acceptance Criteria:**

**Given** the architecture's crate tree (`kernel`, `wire`, `domain`, `application`, `adapters`, `server`, `web`, `daemon`, `cli`)
**When** the workspace is scaffolded with `clippy.toml` Pattern-0 deny-sets, `rust-toolchain.toml` (1.96), checked-in `.sqlx/`, and `xtask`
**Then** each binary builds individually (`cargo build -p server` / `-p daemon` / `-p cli`) and a `--workspace` build is never required
**And** `clippy -D warnings` denies a planted `std::time`/`rand`/`fs`/net/`f64`/`serde_json` import inside `domain`.

**Given** the two dependency-graph CI guards
**When** a planted `adapters → domain` edge or an adapter reachable from the `wasm32` `web` build is introduced
**Then** CI goes red, proving the dependency rule and wasm-clean web are enforced, not documented.

**Given** a throwaway `Ping` tracer command
**When** it round-trips `kernel → wire → domain → application → stub-adapter`
**Then** it compiles, links, and passes — proving the layering composes (no vacuous scaffold).

**Given** the two feature-gated adapter members the 2026-06-22 library-adoption fold introduces — **`adapters/llm`** (existing member; will vendor the rustain `StreamingProvider` slice behind `ModelPort`) and **`adapters/sandbox`** (NEW feature-gated member for the codex sandbox Extract behind `CapabilitySandboxPort`, architecture D47/D48)
**When** the workspace is scaffolded
**Then** both are present as feature-gated members in the daemon's dependency tree (daemon links `llm`+`acquisition`+`sandbox`, **not** `pg`), `adapters/sandbox` is empty-but-compiling (the Extract itself lands in Story 5.3b), and the wasm-clean-`web` guard still reds if either is reachable from the `wasm32` build.

**Given** the third-party vendoring scaffold (architecture "Third-party vendoring & NOTICE") — `third-party/codex/` holding codex's verbatim **Apache-2.0 `LICENSE` + `NOTICE`**, the **rustain MIT `LICENSE`** beside the `adapters/llm` vendored dir, and a per-vendored-crate `MODIFICATIONS.md`
**When** a vendored file is added without its change-notice header, or the aggregated NOTICE is missing from the distribution output
**Then** a **`cargo-deny`/`cargo-about` license + header CI check** reds — and this gate is registered **`REQUIRED`** in the Story-1.1b fail-closed registry as `license_header_notice` (a positive control plants a header-less vendored file and asserts the red).

### Story 1.1b: Fail-closed CI gate registry

As a platform engineer,
I want a fail-closed registry that every later determinism/anti-vacuous gate registers against,
So that a missing or deleted gate turns CI red instead of silently passing — the single enforcement spine.

**Acceptance Criteria:**

**Given** the fail-closed D29 gate registry (`crates/app/src/gates/`; every gate enumerated `REQUIRED` with `pending:<epic>`)
**When** an epic is marked complete while one of its registry entries is still `pending` or lacks a mutation-tested suite
**Then** CI goes red (a positive-control test plants a dummy `pending` entry past its epic and asserts the red).

**Given** the registry-membership rule (the spine for all later gates)
**When** any gate-bearing story across Epics 2–11 lands
**Then** its gate is a **non-`pending` registry entry** and the dep-graph guard **reds if the declared gate is absent** — a positive control registers a dummy port with no suite and asserts the meta-gate catches it.

### Story 1.2: Canonical serialization codec, golden vectors & per-stream hash-chain

As a platform engineer,
I want the frozen canonical codec, golden vectors, and per-aggregate-stream hash-chain in `kernel`,
So that every hash in the system is computed over one deterministic byte representation that cannot silently drift.

**Acceptance Criteria:**

**Given** the Pattern-1 canonical codec (`kernel/canonical.rs`, SHA-256, a `CanonicalBytes` newtype) — distinct from wire JSON and the Postgres row
**When** a value is hashed
**Then** hashing accepts only `CanonicalBytes` produced by the codec (routing `serde_json` into a hash is structurally impossible)
**And** golden vectors (`domain/tests/golden/`) reproduce byte-identically across a platform × serde-version × Rust-release matrix.

**Given** the Pattern-2 per-aggregate-stream hash-chain (`prev_hash` preimage includes the full event header)
**When** the `actor` field alone is changed on an event
**Then** the computed hash changes (header forgery is detectable), and genesis `prev_hash` is 32 zero bytes.

**Given** the anti-vacuous golden gate
**When** a mutant encoder that leaves `HashMap` ordering or `skip_serializing_if` enabled is run
**Then** the golden vectors fail (the gate is proven non-vacuous), and this gate's registry entry flips to implemented.

### Story 1.3a: Append-only event ledger — pure decide/evolve, ledger ports & idempotency

As a platform engineer,
I want the append-only ledger with pure `decide`/`evolve`, the ledger read/write ports, and command idempotency,
So that all convergence state is a deterministic fold over an immutable fact log with exactly-once effect.

**Acceptance Criteria:**

**Given** `domain/substrate` with pure `decide(state, command) -> Result<Vec<Event>, DomainError>` and `evolve(&mut state, event)`
**When** a command is processed
**Then** ordering is by per-stream sequence (never timestamp) and the pure functions perform no I/O.

**Given** `migrations/0001_events.sql` + `0003_processed_commands.sql` and `LedgerWriterPort`/`LedgerReaderPort`
**When** the same `(stream_id, command_id)` is delivered twice
**Then** the first outcome is returned (no second event), enforced by `UNIQUE(stream_id, command_id)` plus an in-transaction dedup (Pattern 4).

**Given** a Postgres `SERIALIZABLE` 40001 conflict surfaced as a typed outcome (Port-Signature Discipline)
**When** it occurs
**Then** the application re-runs `decide()` on fresh state (≤3 attempts, then `Conflict`) — never a blind retry.

### Story 1.3b: Determinism ports (Clock/Rng/Id + freeze primitive) & the replay panic-adapter

As a platform engineer,
I want time/randomness/identity injected via ports — including a clock-freeze primitive — and a replay path that cannot touch the network,
So that replay is byte-identical and the clock-freeze semantics every later epic needs exist in exactly one place.

**Acceptance Criteria:**

**Given** `ClockPort`/`RngPort`/`IdPort` (Pattern 3)
**When** a command needs time/rng/id
**Then** they are injected at the edge and recorded as event attributes **before** the fold; `now()` is never called in `decide`/`evolve`.

**Given** the shared `clock.freeze()` / `frozen_window()` primitive (`crates/ports/src/clock.rs`)
**When** it is defined here
**Then** it is the **single** source of freeze semantics, consumed by 7.3 (`ClockPort=0`), 8.2 (clock-freeze), and 11.2 (frozen-window) — born early, never re-invented per epic.

**Given** the replay path with a panic-adapter on every port (NFR-4)
**When** a test deliberately touches the network on the replay path
**Then** it **panics** (positive control) — a network call on replay is structurally unrepresentable — and a non-toy fixture replays byte-identically.

### Story 1.4: Disposable projections — drop → rebuild → byte-identical

As a platform engineer,
I want projections that are a pure fold over the ledger with a drop→rebuild→identical CI gate,
So that read models are disposable cache and the ledger remains the only source of truth.

**Acceptance Criteria:**

**Given** `migrations/0002_projections.sql` and `application/projections` folds, with `schema_version` on every event and `reducer_version` recorded
**When** all projection tables are dropped and rebuilt from the ledger
**Then** the rebuilt projections are byte-identical to the originals (the D1/D20 gate), and the gate reds if any projection diverges from its ledger-derived value.

**Given** a projection schema change
**When** it is made
**Then** it is a code change (bump `reducer_version` + rebuild), never an ops data-migration, and the `schema_version` upcaster *field* ships even though the upcaster machinery is deferred to the first real migration.

### Story 1.5a: Wire envelope & forward-reserved event fields

As a platform engineer,
I want the versioned wire envelope with reserved provenance/cost/source-capability fields,
So that the cross-tier contract is stable and Epics 10/11 are features, not schema migrations. *(Cross-epic seams are NOT front-loaded as a "define-all-ports" story — each lands with its first consumer: W3C-anchor→1.9, constitution-data→2.1, Source-ACL→3.4, ContentBuffer→3.3. Exception: the **`IdentityPort` seam + dev-stub principal + `Actor{kind,id}` model stay here in E1**, since Story 3.4 consumes the principal before E4's OIDC adapter exists.)*

**Acceptance Criteria:**

**Given** the `wire` crate (deps: `kernel` only — adapter-free, domain-free)
**When** the versioned envelope `{schema_version, command_id, kind, payload}`, the `XxxWire` DTOs, and the SSE tagged union (`DurableFrame{event_id:seq}` vs `EphemeralFrame{...}`, types only) are defined
**Then** the `web` crate built for `wasm32` links `wire` but neither `adapters` nor `application`.

**Given** the "capture-early, enforce-late" reserved fields
**When** an event is written
**Then** the wire envelope carries (initially empty) **provenance/causation**, **cost**, and **source-capability** fields that round-trip losslessly, so the later DAG (E10) and cost/source-set (E11) read recorded data rather than migrating it.

### Story 1.5b: Data-driven Notification contract

As a platform engineer,
I want the Notification payload defined once as data-driven,
So that every later epic that notifies (E3 delivery, E8 lazy-consensus, E11) emits without re-opening the port.

**Acceptance Criteria:**

**Given** the Notification contract (`application/ports/notification.rs`)
**When** a new notification kind is later needed
**Then** it is expressible as a **data-driven payload** (`kind` + structured body) **without editing the port** — a test adds a kind and touches no port file (the FSM + fault adapter are built at first consumer, Story 3.5).

### Story 1.6: Shared Renderer — server-side markdown & diagrams to sanitized output

As a Member,
I want artifact and comment content rendered as faithful, sanitized rich markdown and diagrams,
So that I can read AI-drafted documents with full fidelity and no active content can ever reach another Member. *(FR-34)*

**Acceptance Criteria:**

**Given** `ContentRenderPort` (`application/ports`) + a feature-gated `adapters/render` reachable only from the `ssr` tree (Pattern 5)
**When** markdown and a mermaid-class diagram are rendered
**Then** output is **sanitized HTML + static SVG** with syntax-highlighted code and inline/display math, performed server-side and hydrated by the WASM client (which never renders untrusted markdown itself).

**Given** untrusted comment markdown containing a `<script>` or an event handler
**When** it is rendered
**Then** the sanitizer strips it (no script execution, no active content), and a **sanitizer-bypass mutant fails the conformance suite** (anti-vacuous; the registry entry flips).

**Given** a diagram or math source that fails to parse
**When** it is rendered
**Then** it degrades to a legible placeholder/error, never to executed or raw unsafe output, and the same renderer/feature-set serves every surface (one renderer, one feature set).

**Given** the epistemic-badge provenance contract (UX-DR5; the render-time chokepoint, per Sally)
**When** the renderer emits any AI-derived content
**Then** it carries an epistemic-badge driven by a **provenance field on the content** — AI content **cannot render without a tier** — so downstream surfaces (5.6 clarification, 6.2 proposals, 7.5 applied, 10.1 DAG nodes) reuse this contract rather than re-implementing the badge.

### Story 1.7a: Design tokens, 3-view shell, command-palette skeleton & a11y gate

As a Member,
I want a keyboard-navigable 3-view workspace styled from the design tokens with the accessibility floor enforced,
So that the editorial surface and a11y discipline exist from day one for every later feature to build on.

**Acceptance Criteria:**

**Given** the DESIGN.md tokens compiled to Tailwind config / CSS custom properties (UX-DR1)
**When** the app renders in light or dark
**Then** both registers are fully token-driven from one identity (UX-DR2), fonts use the system serif/`system-ui`/mono stacks with a self-host webfont seam, and no component reads raw hex.

**Given** the Dioxus SSR + Axum server and WASM `web` shell
**When** a session opens
**Then** it renders the **3-view shell** (rail · document · convergence panel, DAG as a toggled third view) with the DAG **lens slot reserved** in the IA (UX-DR22), and the **command-palette skeleton** (`⌘K`) exists with the per-action-shortcut **Definition-of-Done rule** recorded (UX-DR27: each later primary-action story registers its shortcut + palette entry).

**Given** the accessibility floor (UX-DR21, UX-DR31; NFR-6)
**When** any interactive element receives focus
**Then** it shows the `{focus-ring}` 2px outline + 2px offset (never the default browser outline), and the **automated a11y gate runs on the shell key flow with 0 violations** (wired now, registered in the 1.1b gate registry, though components arrive across later epics).

### Story 1.7b: Session-list home (entry surface)

As a Member,
I want a dashboard/session-list home,
So that I have a door into the product — I pick or create a session, never land single-session-direct. *(UX-DR23)*

**Acceptance Criteria:**

**Given** the dashboard/session-list home
**When** a Member opens the app
**Then** it is the entry surface (enter a session, never single-session-direct) showing each session's basics; the rich "While You Slept" / paused-marker garnish is added by later epics (E3/E8/E11).

### Story 1.8: Import a BMAD artifact as an Artifact

As a Member,
I want to import a BMAD workflow output as an Artifact,
So that I can start a convergence session on an AI-drafted document. *(FR-1, FR-25)*

**Acceptance Criteria:**

**Given** the BMAD Adapter and `AcquisitionPort` with a trivial `LocalFileAdapter` (git/mount adapters are deferred to Epic 4)
**When** a supported BMAD output is imported
**Then** it converts to an Artifact without manual reformatting and renders via the Shared Renderer with **stable span anchors**.

**Given** the imported Artifact
**When** it is created
**Then** the **original source reference is retained** (for later Source Grounding + access inheritance) and the import is recorded as an immutable event in the ledger.

**Given** an updated source
**When** it is re-imported
**Then** a **new Artifact version** is created — never a silent overwrite — and the version event is recorded.

### Story 1.9: Anchor a rich-markdown comment to a span, recorded immutably

As a Member,
I want to anchor a rich-markdown comment to any span of the Artifact and have it permanently recorded,
So that my feedback is durable, attributed, and traceable — closing the foundation's import→render→comment→recorded loop. *(FR-2, FR-20)*

**Acceptance Criteria:**

**Given** a selected span in the document
**When** I open the composer (`c`) and post a comment
**Then** a **Rich-Markdown Comment** (comment-card, UX-DR3) is anchored with W3C selectors (stable-unit-id + `TextQuoteSelector` + `TextPositionSelector` fallback) and stores its span, author, and timestamp.

**Given** a posted comment
**When** it is recorded
**Then** it is appended immutably to the Provenance DAG with a causal link to the Artifact span (FR-20), and the comment event **replays byte-identically** (NFR-4).

**Given** all Members within the source ACL
**When** they view the Artifact
**Then** they see all Comment Threads (transparency-as-defense), and the comment renders via the Shared Renderer (rich markdown, FR-34).

**Given** a comment whose anchor identity must survive later applied changes
**When** the anchor is stored
**Then** it uses the stable W3C selector identity from Story 1.5 (re-anchor/orphan *transitions* and the orphan-tray UI are deferred to Epic 3, but the anchor identity is stable here — never byte offsets).

---

## Epic 2: Constitution Interpreter

The pure-domain policy engine every later decision reads: a total, non-Turing-complete interpreter that folds the team's governing parameters (consensus threshold, vote budget, weighting, grounding, lazy-consensus rules) as versioned **data**, with a `folded == pinned` self-check that proves it consumer-independently. Ships the D33 constitution-as-data seam — SHAPE enums, content-addressed amendments, `RoundOpened.policy_slice`, signed/anchored Genesis — with the governance/meta-convergence *process* deferred to v2. Floated early per the architect's ruling; FR-45 eligibility/weighting (Epic 7) and Session Config edits (Epic 11) read it. **Intentional substrate epic — no direct user-facing FR by design, not a coverage gap** (readiness review 2026-06-22): its value surfaces through the consuming FRs below; a user-facing rules-viewer was considered and declined (a feature bolted onto substrate to satisfy a checkbox is a false requirement).

**FRs:** none numbered — **substrate by design**; realizes architecture D33/D33.a/D33.b/D33.f + D6; underpins FR-16, FR-35, FR-45 (surfaced via E7/E8/E11) · **NFRs:** NFR-2, NFR-4

### Story 2.1: Constitution-as-data model — SHAPE / PARAMETER split

As the platform team,
I want the team's governing rules expressed as closed coded forms with data-substituted numbers,
So that policy is versioned, auditable data — never hand-written authority frozen into the compiler or a runtime DSL.

**Acceptance Criteria:**

**Given** the audit boundary SHAPE-vs-PARAMETER (D33)
**When** a formula is defined in `domain/constitution`
**Then** SHAPE is a closed `#[serde(tag="kind")]`-style coded enum per formula (`WeightFormula::LinearV1{…}`, `GroundingFormula::StepV1`, `ApprovalPolicy` selector — single-variant allowed), interpreted by a `match` with **no evaluator**, and PARAMETER is `Decimal` coefficients only.

**Given** the determinism rules (D11, Pattern 1)
**When** a constitution instance is serialized
**Then** it is **decimal-only** (float denied by lint), uses canonical deterministic (de)serialization included in the golden master, and `constitution_version` = SHA-256 over the canonical bytes.

**Given** the rule "data may only substitute numbers into a known closed form"
**When** an amendment attempts branching / loops / composition / user-authored arithmetic
**Then** it is rejected as requiring a new coded SHAPE — there is no DSL ("if there is no evaluator, there is no evaluator to audit").

### Story 2.2: Deterministic total interpreter & the folded==pinned self-check

As the platform team,
I want a pure, total interpreter with a genesis-replay self-check,
So that a decision is reproducible from `(constitution_bytes, interpreter_version, inputs)` and the "policy is data" seam is a verifiable invariant, not a liability.

**Acceptance Criteria:**

**Given** `interpret(policy_slice, ctx) -> PolicyOutcome` in the pure core
**When** it is evaluated
**Then** it is **total and bounded (non-Turing-complete)** over its declared input domain, and the same bytes + same pinned `interpreter_version` always produce the same outcome (fixed-point; no float, map-order, or locale dependence).

**Given** the keystone self-check (D33.b) — run against a **real constitution instance, not a toy** (Murat's condition)
**When** the system replays from genesis and independently re-folds the constitution
**Then** `folded_hash == pinned_hash` or the round is **poison → halt**, with a perturbation **positive control** (mutate one byte → the check halts).

**Given** the content-addressed constitution store
**When** a referenced constitution hash is missing
**Then** the lookup **panics — it never falls back to "current"** (silent drift is structurally prevented).

### Story 2.3: Genesis & Amended events, content-addressed store & version axes

As the platform team,
I want every constitution change recorded as a content-addressed, lineage-chained event under explicit version axes,
So that the rules are `git blame`-able and multi-year replay stays reproducible.

**Acceptance Criteria:**

**Given** the invariant "all constitution state change is a `ConstitutionAmended` event" (plus `ConstitutionGenesis`)
**When** the constitution changes
**Then** the change is an append-only event whose bytes live in the content-addressed store, and meta-convergence can later become *just another producer* of that event with zero kernel/schema change.

**Given** the three orthogonal version axes (D33.b)
**When** replay runs
**Then** `reducer_version` (code, monotonic), `constitution_version` (data, declares `min_reducer_version`), and `schema_version` (payload, upcasters) compose so replay needs only `code_version ≥ min_reducer_version` (a subset check, not a cross-product).

**Given** lineage integrity (F3, D33.a)
**When** an amendment is recorded
**Then** it carries a `parent_constitution_hash` (non-forgeable lineage), and `ConstitutionGenesis` is signed and Rekor-anchored (D7), with a descent hash-chain walk that rejects a tampered/contested parent.

### Story 2.4: RoundOpened policy-slice pin & event-sourced policy inputs

As the platform team,
I want each round to freeze the exact rule slice and inputs it is decided under,
So that a decision is replay-stable and a mid-session rule edit can never retroactively change a past round.

**Acceptance Criteria:**

**Given** the D6 round-open pin extended for constitution-as-data (D33.b)
**When** a round opens
**Then** `RoundOpened` embeds a **self-contained `PolicySlice`** the reducer math reads *exclusively*, while the `constitution_version` content-hash is recorded as **provenance metadata only** (exactly one source of truth for the computation), and slice-extraction correctness is a write-time CI check.

**Given** a mid-session rule edit
**When** it is made
**Then** it takes effect from the **next** round; the currently-open round is pinned and unaffected.

**Given** policy-formula inputs (e.g. `blast_radius`)
**When** a decision is computed
**Then** the inputs are **event-sourced / frozen at decision time**, never recomputed from live state, enforced by a positive control (a live-state recompute makes replay diverge and is caught).

### Story 2.5: Static admissibility validator & honest bootstrap (no implicit owner)

As the platform team,
I want malformed or capture-enabling amendments rejected before ratification and the seed constitution labeled honestly,
So that the engine cannot be bricked or quietly captured, and no operator gains governance authority by installing it.

**Acceptance Criteria:**

**Given** the substrate admissibility validator (D33.a, pre-ratification)
**When** an amendment is proposed
**Then** an inadmissible one is rejected as **malformed** — threshold ∉ (0, electorate], a formula not total over its declared domain, an unreachable quorum, or rank/title/seniority used as a weight *input* — and the validator is mutation-tested (removing a constraint check reds the gate; majority negative cases + validator mutation = anti-vacuous).

**Given** bootstrap legitimacy (D33.f)
**When** the instance starts on `constitution-0`
**Then** it is labeled **`FOUNDER-POSITED, UNRATIFIED, blast-radius=total`** (epistemic status, not laundered), runs in **provisional mode** (low-risk only) until a first ratification, and the installer **cannot** flip to authoritative mode by their own authority.

**Given** the no-implicit-owner constraint (D33.f, D22/D27 reinforcement)
**When** the data model is inspected
**Then** **no privileged `owner`/`admin` role exists anywhere** — any such concept is a non-privileged provenance tag — and no standing single-identity emergency override around constitution convergence exists.

---

## Epic 3: Live Multiplayer, Presence, Access & Delivery

Make the canvas live and shared: real-time projection over SSE, honest decaying presence, block-level optimistic concurrency with non-destructive conflict resolution and the orphan tray, and source-inherited access (ACL-hidden content is simply absent). Also builds the **delivery substrate once, here** — `NotificationPort` + `DeliveryFaultPort` + fault adapter + the append-only Delivery Receipt + the notifications inbox / "While You Slept" shell — so Epic 8's "silence ≠ yes" and Epic 11's frozen-window suppression gates share one fault-injection seam.

**FRs:** FR-3, FR-26, FR-46, FR-33 *(delivery infra; consumed by Epic 8)* · **NFRs:** NFR-1, NFR-7 · **UX-DR:** 17 (presence-chip, human states), 19 (reconciliation card), 20 (orphan tray), 24 (inbox / While You Slept), 29 (connection-loss / ACL-hidden states), 31 (presence-announcement floor)

### Story 3.1: Real-time projection transport — SSE down, POST up, Last-Event-ID resume

As a Member,
I want others' contributions to appear on the shared document in real time and survive a reconnect without gaps,
So that the team collaborates live without manual refresh or lost updates. *(FR-3, NFR-1)*

**Acceptance Criteria:**

**Given** the SSE endpoint (single stream) + POST command routes in `server` over HTTP/2 (D45), using the `wire` SSE tagged union from Story 1.5
**When** another Member posts a comment
**Then** I see it without manual refresh, delivered as a `DurableFrame{event_id:seq}` (which sets the SSE `id:` line) — `EphemeralFrame`s never set `id:`.

**Given** a dropped connection
**When** the client reconnects with `Last-Event-ID`
**Then** it pulls exactly the missed gap from the event store (the store **is** the replay buffer) — gap-free (the `last_event_id_gap_free` gate), with no fabricated deltas.

**Given** the inter-instance change bus (`ChangeFeedPort`, Postgres `LISTEN/NOTIFY`)
**When** a `NOTIFY` doorbell is missed
**Then** a periodic seq-reconcile backstop recovers it (the `NOTIFY-missed-recovery` gate) — `NOTIFY` is an id-only doorbell; the truth is always the `Last-Event-ID` pull. The daemon is **not** a `LISTEN/NOTIFY` participant (it dials out via `JobQueuePort`, unchanged).

**Given** the `realtime_truth_harness` and NFR-7 targets (the former Story-3.7 budgets, folded here per the no-orphan-harness rule)
**When** frames are dropped/delayed/reordered (via the Story 3.5 `DeliveryFaultPort`) under the capacity targets (~50 active editors / ~100 observers per session, ~500 connections/server) over a **stated sample of N ≥ 10,000 propagations**
**Then** **convergence-under-loss** holds as **STATE/projection convergence** (all clients reconverge to the identical materialized view — not a decision-outcome assertion), comment/vote propagation is P95 ≤ 500 ms (P99 ≤ 1 s), reconnect catch-up P95 ≤ 2 s, with **dropped-event rate < 0.1% over N** and `last_event_id_gap_free` holding.

### Story 3.2: Ephemeral presence — honest decaying states, never in the ledger

As a Member,
I want to see who is present and where, with states that decay honestly,
So that I have accurate co-presence without ever being misled by a stale cursor — and presence never pollutes the durable record. *(FR-46, NFR-7)*

**Acceptance Criteria:**

**Given** `PresencePort` + `PresenceBusPort` and the UNLOGGED presence table (`migrations/0011_presence.sql`)
**When** a Member is active then goes silent
**Then** their region-level presence-chip (UX-DR17) shows distinct states — viewing `◎` / active `✎` / away `☾` / stale-gone `◌` (AI-generating `✦` arrives in Epic 5) — decaying present → away → gone via a heartbeat ramp, **never drawn as fresh when stale**.

**Given** the ephemeral-separation invariant (D45/D21; NFR-7 counter-metric)
**When** any presence or cursor update occurs
**Then** it **never produces a durable table row or a Provenance DAG entry** — proven by the **ephemeral-leak canary**, and an injected leak-mutant **fails** the gate (anti-vacuous); presence is snapshot-on-connect, never resumed.

**Given** the presence-announcement floor (UX-DR31; NFR-6)
**When** presence changes
**Then** only capability-changing transitions announce (join/leave debounced-polite, conflict assertive); cursor/viewing movement is silent, and identity always carries the person's name in text (never color/position alone).

**Given** the generic ephemeral-frame-interrupt property (the machinery for Epic 5/7's mid-token gate, folded from Story 3.7)
**When** an ephemeral frame stream (e.g. a presence burst) is interrupted mid-stream
**Then** **nothing durable is committed** — proven generically here, with the generation-specific instance deferred to Story 5.7.

### Story 3.3: Optimistic concurrency & non-destructive conflict resolution

As a Member,
I want to edit the document directly and never lose my text to a concurrent editor,
So that real-time co-editing is safe and a collision becomes a calm reconciliation, not a destructive overwrite. *(FR-46, NFR-7)*

**Acceptance Criteria:**

**Given** direct block editing of the document body as a **server-authoritative single-writer** write (D26; everything is cold/provisional pre-ratification, so the settled-region gate is deferred to Epic 8)
**When** a Member submits a block edit with a stale `expected-version`
**Then** the server returns **409** and the client **rebases** (D46 optimistic concurrency = server-side conflict *detection*, **not** optimistic UI — the body is never client-side speculative).

**Given** a genuine concurrent conflict on the same block
**When** it is resolved
**Then** the losing edit is **preserved and shown side-by-side** via the reconciliation card (UX-DR19) — never silently dropped — and a presence soft-lock ("X is editing here") prevents most collisions before they happen.

**Given** the CRDT-ready seam (D46) — **this story owns the ContentBuffer block+version seam** (relocated from E1, born at first consumer)
**When** a block commits
**Then** content is produced by the ContentBuffer and **materialized to a snapshot fact at commit**, so a CRDT engine is a v2 drop-in without touching the spine; the same-block conflict-rate revisit trigger (>2–5%) is recorded, not guessed.

**Given** the `region_routing` seam born here as a single-target / always-allow stub (`ports/region_routing.rs`, distinct from `model_routing`)
**When** a block edit is routed
**Then** it passes through the seam with a maturity hook stubbed always-allow — so Epic 8.1a only **flips the hook** to multi-region maturity dispatch, never retrofits a guard into this write path.

**Given** a comment whose W3C anchor fails to rebase after a block edit (UX-DR20; the same user moment as reconciliation, per Sally)
**When** re-anchoring fails
**Then** the comment moves to the **orphan tray** with its original quote — re-anchor or resolve, **never silently dropped** — and the re-anchor/orphan transitions are themselves recorded events.

### Story 3.4: Source-inherited access boundaries

As a Member,
I want to see exactly the content my source access entitles me to — no more, no less,
So that the system never widens exposure and hidden content is never even advertised. *(FR-26)*

**Acceptance Criteria:**

**Given** `AuthorizationPort` resolving the source-inherited ACL into recorded snapshot facts (D22, `migrations/0007_access.sql`), defining the **Source-with-ACL entity here** (relocated from E1, born at first consumer) against the Epic-1 `IdentityPort` stub principal (OIDC swaps in at Epic 4)
**When** a Member lacks access to a source per its ACL
**Then** the corresponding Artifact content and Comments are **simply absent** — no "you don't have access" wall that advertises hidden material (UX-DR29).

**Given** an access decision
**When** it is made
**Then** it is recorded as an auditable, replayable fact alongside the relevant events, with Postgres RLS as a defense-in-depth backstop for the multi-tenant deployment.

**Given** direct navigation to an unauthorized item
**When** it is attempted
**Then** it resolves to the honest empty/not-found state, never a teaser.

### Story 3.5: Delivery-confirmed notification infrastructure

As a Member,
I want to be notified of items awaiting my response, with a confirmed delivery record distinct from "online",
So that the lazy-consensus guarantee in Epic 8 can stand on a real "this was delivered and seen" fact — not a guess. *(FR-33 infra; consumed by Epic 8)*

**Acceptance Criteria:**

**Given** `NotificationPort` exposing a delivery-status FSM (`Queued / Sent / Delivered / Confirmed / Failed`) over the data-driven Notification payload (Story 1.5), with `migrations/0005_notify.sql`
**When** an item awaits a Member's response
**Then** a notification is generated and `Ok(())` is **not** treated as delivered — a **Delivery Receipt** is recorded as an **append-only fact** only on delivered + seen/acknowledged, distinct from presence/online status.

**Given** the shared fault infrastructure (Murat's condition b)
**When** `DeliveryFaultPort` + its fault adapter are built **here** (drop/delay/reorder)
**Then** they are the single seam consumed by Epic 8 ("silence ≠ yes") and Epic 11 (frozen-window), registered as `delivery_fault_seam_shared` in the D29 registry whose mutation **reds both** consumers.

**Given** the durable record
**When** delivery and notification events occur
**Then** Delivery Receipts and notification events are recorded in the Provenance DAG; presence is **not** a delivery signal (the two are never conflated).

### Story 3.6: Notifications inbox & "While You Slept" recap shell

As a Member returning after time away,
I want an inbox that separates "awaiting me" from "who's online" and recaps what happened while I was gone,
So that I regain context without a meeting and trust that nothing was conflated. *(FR-33; UX-DR24)*

**Acceptance Criteria:**

**Given** the notifications inbox (`g i`)
**When** I open it
**Then** "items awaiting *your* response" (tied to a **confirmed Delivery Receipt**) are shown in a column **distinct** from online presence (two separate columns; the distinction is conveyed in text for screen readers, NFR-6).

**Given** the "While You Slept" recap shell
**When** I return
**Then** it groups three honest buckets — what my input became / what was decided while I was away / what now awaits me — populated minimally here and enriched by later epics.

**Given** a dropped real-time connection (UX-DR29)
**When** the SSE stream drops
**Then** the workspace shows "Reconnecting — showing last synced state" and marks the view **read-only until resync** (no local domain compute, no fabricated deltas); on reconnect it replays from the ledger and clears the banner.

---

## Epic 4: Instance Onboarding & Setup

An operator initializes the instance and can re-run it as a live Setup & Health view: LLM providers + non-billable connectivity checks, git/PAT credentials, read-only host mounts, and the MCP/skills registry — infrastructure-only, conferring **no governance authority**, with all secrets in the Secret Store and never the ledger. Stands up `KeyStorePort`, `HealthProbePort`, `McpClientPort`/`SkillRegistry` (registered with a refuses-to-invoke test, invocation deferred), the filesystem `AcquisitionPort`, and OIDC as the real adapter behind Epic 1's `IdentityPort` seam. Precondition for the model-driven epics.

**FRs:** FR-38, FR-39, FR-40, FR-41, FR-42 · **NFRs:** NFR-5 · **UX-DR:** 12 (setup-stepper), 13 (health-check-row), 14 (secret-field), 26 (onboarding / Setup & Health view)

### Story 4.1: First-run Onboarding wizard & re-runnable Setup & Health (no authority)

As an operator,
I want a guided first-run wizard that I can re-run as a live Setup & Health view,
So that I can stand up the instance's infrastructure — gaining no power over the team's decisions by doing so. *(FR-38)*

**Acceptance Criteria:**

**Given** the `server` setup route + `cli` `setup`/`doctor`, with the setup-stepper (UX-DR12, step state by weight not hue)
**When** an operator runs onboarding
**Then** it walks instance basics (identity/OIDC, database, signing-key custody) → providers → credentials → mounts → MCP/skills → a health summary, and is re-runnable as a Setup & Health view (UX-DR26).

**Given** the no-authority constraint (D33.f; no implicit owner)
**When** the wizard is run or re-run
**Then** it states up front that setup configures infrastructure but **confers no governance authority**, and **never grants the runner an admin/owner role or any governance privilege** — a test asserts no privileged actor is created.

**Given** the secret/non-secret split
**When** configuration is saved
**Then** **non-secret** config (which providers/mounts/servers are configured, tier assignments, mount paths) is recorded as auditable instance-config facts (`migrations/0009_instance_config.sql`); **secrets are never recorded** in the Provenance DAG.

**Given** identity and additional daemons
**When** OIDC is configured and a second daemon is added
**Then** OIDC becomes the real adapter behind Epic 1's `IdentityPort` seam (D23) conferring no privilege, and additional daemons enroll via a per-machine flow reusing the per-device credential (not the full wizard).

### Story 4.2: Secret Store custody & write-only secret fields

As an operator,
I want every credential stored write-only in the Secret Store and provably absent from the record,
So that a leaked ledger or projection can never expose an API key, PAT, or token. *(FR-39/40/42 custody; D14/D24)*

**Acceptance Criteria:**

**Given** `KeyStorePort` extended to hold provider API keys, git PATs, and MCP server tokens (OS-keyring / age-encrypted / KMS)
**When** a secret is entered via a secret-field (UX-DR14)
**Then** the field is **write-only** — set/replace only, **never echoed back** (it shows only "set · stored in the secret store"), and the value never reaches a projection or the DAG.

**Given** the hard secret-custody invariant (D14/D24)
**When** the ledger and projections are scanned
**Then** the **ledger-scan canary asserts no secret ever appears in any event or projection** (a security gate registered fail-closed), and an injected secret-in-event mutant **fails** it (anti-vacuous).

**Implementation note (library-adoption fold, D47/D48):** the self-host OS-keyring `KeyStorePort` backend is **adopt-as-dep `codex-keyring-store`** (`keyring 3.6` + platform backends: secret-service/dbus, security-framework, windows-native — no HTTP/tokio/rustls conflict). The **D14 per-subject crypto-shredding** custody path takes **`codex-secrets`/`age` as a REFERENCE only** (ChaCha20Poly1305 + x25519 + scrypt usage pattern), **not a dependency** — IdeaPot builds its own per-subject keying (codex stores general secrets, not per-subject shred keys). Both are daemon/self-host-side and never touch the ledger.

### Story 4.3: LLM provider configuration & non-billable connectivity checks

As an operator,
I want to add LLM providers with tiers and verify them without being billed,
So that the convergence engine has reachable models and a misconfiguration degrades honestly instead of fabricating. *(FR-39, NFR-5)*

**Acceptance Criteria:**

**Given** provider configuration (key via `KeyStorePort`, cheap/frontier tier assignment)
**When** a provider is added
**Then** its tier assignment feeds intelligence-tiered routing (FR-28), and the key is write-only.

**Given** the connectivity check via `HealthProbePort`
**When** it runs
**Then** it uses a **non-billable** endpoint (model-list/health, **not** a billed completion) — proven by a **no-bill positive control asserting zero billable calls** — and reports `✓ reachable` / `✗ unreachable` / `○ skipped` via the health-check-row (UX-DR13, neutral icon-led, **never** trust-teal).

**Given** an unreachable or misconfigured provider (NFR-5)
**When** convergence later needs it
**Then** it degrades gracefully with a visible signal — it **never fabricates** a proposal — and the check is re-runnable on demand.

**Implementation note (library-adoption fold, D47/D48) — two complementary deltas:**
- **(codex) Catalog.** The model-capability catalog feeding tier routing (FR-28) + D2 model-id pinning is **vendor-and-wrap `codex-model-provider-info`** (pure metadata; **cut the codex-api / app-server-protocol types deps**; keep `schemars`/`serde`/`http`). This catalog is the **single source of truth** for capability/tier metadata.
- **(rustain) Non-billable probe — AC2 gets EASIER.** The `HealthProbePort` non-billable check is the **vendored rustain `connectivity_probe()`**, which already implements the exact **✓ reachable / ✗ unreachable / ○ skipped** FSM (`GET /v1/models` Anthropic/OpenAI, `GET /api/tags` Ollama; `401/403→AuthenticationFailed`, transport→`Offline`, `404/405→EndpointUnsupported`) — reuse it as the adapter rather than building the FSM.
- **Catalog-ownership reconcile (no double catalog):** `codex-model-provider-info` **IS** the catalog; rustain's `model_catalog_cache` is **STUBBED**, and rustain's `ModelDescriptor.pricing_tier` is **reference-only**. Tier assignment stays IdeaPot config.

### Story 4.4: Acquisition credentials — git auth / PAT

As an operator,
I want to configure the git credentials the daemon uses to read repositories,
So that context acquisition works within the trust boundary without widening anyone's access. *(FR-40)*

**Acceptance Criteria:**

**Given** git auth / PAT configuration
**When** it is saved
**Then** the credential is stored in the Secret Store, **never** the Provenance DAG (write-only field).

**Given** the auth check
**When** it runs
**Then** an authenticated `ls-remote` reports `reachable / unreachable / skipped` (health-check-row).

**Given** the access model
**When** acquisition runs with the credential
**Then** access to acquired content remains **source-inherited** (FR-26) — credentials **enable** acquisition; they do **not** widen any Member's access.

### Story 4.5: Read-only host volume mounts

As an operator,
I want to grant the daemon read-only access to specific host paths,
So that local documents become acquirable context with no risk of the daemon reading or writing outside the allowlist. *(FR-41)*

**Acceptance Criteria:**

**Given** the filesystem as a first-class `AcquisitionPort` source (D40)
**When** a host path is mounted
**Then** it is a **read-only allowlist entry** in the daemon capability manifest (D5), and the reader **canonicalizes and confines** every path to a mounted root — symlink-escape and `..`-traversal are **rejected, fail-closed**.

**Given** a mount check
**When** it runs
**Then** it reports whether each path is accessible (`reachable / unreachable / skipped`), and an absent mount fails closed (the source shows unavailable, not empty/partial silently — NFR-5).

**Given** the no-write rule
**When** the daemon operates
**Then** it has **no write path** to host disk, and a mounted path is later selectable into a session's Input & Source Set (Epic 11) — content acquirable only on the intersection of manifest ∩ session set.

**Implementation note (library-adoption fold, D47/D48):** the read-only mount manifest defined here is **enforced inside the daemon capability sandbox** — the OS-confinement (bwrap/seccomp/Landlock) that wraps daemon capability execution lands in **new Story 5.3b** (`CapabilitySandboxPort`); the canonicalize/confine + symlink-escape/`..`-traversal rejection above is the policy this story owns, and 5.3b is where it executes under OS confinement.

### Story 4.6: MCP servers & skills registry (seam-first, invocation deferred)

As an operator,
I want to register MCP servers and skills that will be available to Agents,
So that the capability is configured now while invocation stays an inert, honestly-labeled seam until v2. *(FR-42)*

**Acceptance Criteria:**

**Given** `McpClientPort` + `SkillRegistry` with specs in `resources/mcp/` + `resources/skills/`
**When** an MCP server or skill is registered
**Then** it is recorded as versioned, **non-secret** instance config (any credentials go to `KeyStorePort`), and reads honestly as **"registered · available for later," never "active."**

**Given** the invocation-deferred seam (D41) with a **differential positive control** (Murat — a suppression gate needs both arms)
**When** the harness exercises both arms
**Then** the **positive arm** (a synthetic eligible call path) shows the seam *can* observe an invocation, and the **violation arm** (an attempt to invoke during convergence) is **refused with zero billable calls** (reusing the 4.3 no-bill assertion) — so "refuses to invoke" is proven against a path that would otherwise invoke, not a dead one.

**Given** future activation
**When** invocation is later enabled (additively)
**Then** the defined treatment applies — a tool/skill result is a **machine-asserted utterance**, redacted before append (D14), sanitized at the content boundary (D35), and capability-gated (D5) — requiring no kernel/schema change.

**Implementation note (library-adoption fold, D47/D48):** `McpClientPort` is **rebuilt on a CURRENT `rmcp` directly — NOT vendored from `codex-rmcp-client`** (its explicit `reqwest = "0.13"` pin is a 3-way conflict vs IdeaPot's reqwest 0.12 — a hard blocker; both adoption plans agree: do not vendor it). **Preferred reference = rustain's `adapters/mcp`** (idiomatic rmcp-1.0, separable, stdio-only, ~2–3h to decouple from rustain's `AppEvent`/domain models) over the cross-runtime codex client. Invocation stays **deferred** (D41); this note only fixes the rebuild target + reference, not the deferral.

---

## Epic 5: Model-Saga, Async Clarification & Generation

The system's first AI behaviors, on a proven LLM substrate. **5a (substrate, no standalone demo):** the `ModelPort` + `JobQueuePort` + daemon thin-worker dial-out + redaction saga — with the "no-secret-reaches-the-ledger" redaction canary as story 1, a gate-1 blocker. **5b (features):** the Async Clarification Loop and Comment-as-Prompt Generation, fed by the Context Curator + tiered acquisition/routing with cost recorded as facts. The **epistemic-badge and provenance-pill land here** — the moment any AI content appears it carries its tier and lineage.

**FRs:** FR-4, FR-5, FR-6, FR-23, FR-24, FR-27, FR-28, FR-43 · **NFRs:** NFR-4, NFR-5 · **AR:** AR-11 · **UX-DR:** 5 (epistemic-badge), 15 (prompt-card), 16 (provenance-pill), 17 (presence-chip, AI-generating), 29/33 (silence-is-a-feature)

### Story 5.1a: ModelPort & the redaction canary *(gate-1 blocker)*

As the platform team,
I want the LLM-call port with redaction proven before any real key flows,
So that no AI behavior can ever leak a secret into the immutable ledger. *(AR-11; D18/D14/D2)*

**Acceptance Criteria:**

**Given** `ModelPort` (redacted envelope in → frozen machine-asserted utterance out, D2) with redaction as a deterministic pure transform run server-side before append (D14)
**When** an envelope containing a secret is assembled
**Then** redaction removes it and the **redaction canary asserts no secret reaches any event** — an injected secret-in-envelope mutant is **caught by the canary itself** (this is story 1 of the epic, a gate-1 blocker, registered in the 1.1b registry).

**Implementation approach (library-adoption fold, D47/D48 — NO new story; 5.1a already IS ModelPort).** The `ModelPort` is realized by **vendoring the rustain `StreamingProvider` slice** (~12 files) into `adapters/llm` behind the IdeaPot-owned `ModelPort` (MIT, reqwest 0.12 — no version conflict). The "frozen machine-asserted utterance" of AC1 is an **IdeaPot-owned D2 bundle ASSEMBLED from the vendored provider stream** (investigation Deduction 2 — IdeaPot owns the canonical bytes; vendored `StreamChunk`/`UsageInfo` stay adapter-internal). The bundle **carries `provider_response_id` where available** (Anthropic = wire `message.id`, OpenAI = wire `id`, both recoverable) and **HONEST-NULL for Ollama** (D8/D16 — record `None`, never synthesize), and **preserves the raw wire `finish_reason` string alongside the collapsed enum** (the rustain mapping is lossy). **Sampling params recorded AS-SENT (temperature + max_tokens)** — top_p/seed are NOT mandated (recording params the caller never sent would violate D2/D16 epistemic honesty; user-ratified). Redaction stays an app-layer pure transform **before** the call, so the canary above is unaffected. **Cut line:** copy ~12 files; inline `normalize_base_url` (~10 lines); stub `model_catalog_cache`; SKIP `adapters/provider/{router,registry}` + `domain/models/router` (IdeaPot owns routing, Story 5.4).

### Story 5.1b: Durable job queue

As the platform team,
I want a crash-safe durable job queue for async agent work,
So that clarification/convergence/generation run as reclaimable jobs without new infra. *(D19)*

**Acceptance Criteria:**

**Given** `JobQueuePort` + a Postgres `SELECT … FOR UPDATE SKIP LOCKED` adapter
**When** two workers claim concurrently
**Then** exactly one wins (a required adversarial conformance scenario, D32) and a crashed worker's job is reclaimed on visibility-timeout.

### Story 5.1c: LLM-call saga, daemon dial-out & replay-as-fact

As the platform team,
I want the model call expressed as a process-manager saga over a credential-less daemon worker, replayable from recorded facts,
So that orchestration is server-authoritative and replay never re-invokes a model. *(D34/D18/NFR-4)*

**Acceptance Criteria:**

**Given** the D34 saga (`decide → LlmCallRequested{redacted_envelope} → shell ModelPort → LlmCallReturned → decide → UtteranceRecorded`)
**When** a model call runs
**Then** orchestration + context assembly run server-side, the daemon is a **credential-less thin worker** that calls the provider with the given bytes verbatim and never reads the ledger.

**Given** replay-as-fact (D42/NFR-4) with a **differential control** (Murat)
**When** the ledger is replayed
**Then** the **record arm witnesses a real model call** (via a stream-native cassette) while the **replay arm re-reads the recorded utterance and never re-calls the model** — a network call on the replay path is structurally unrepresentable (panic-adapter) — and the **cassette format is stream-native** (token deltas) so 5.2/5.7 extend rather than rebuild it.

**Implementation note (library-adoption fold, D47/D48):** the stream-native cassette records the **drained `BoxStream<StreamChunk>` deltas** from the vendored rustain provider **PLUS the assembled IdeaPot D2 bundle** (incl. `provider_response_id`). The vendored slice is **off the replay path** (Deduction 3) — it is a pure dial-out invoked only by this saga; the panic-adapter / replay-re-reads-never-recalls contract is preserved unchanged. The recorded utterance includes the full provenance bundle.

### Story 5.2: ModelPort provider-failure cassette suite

As the platform team,
I want recorded provider-failure transcripts driving deterministic degradation,
So that a flaky or hostile provider never fabricates output and the contract is proven non-vacuously. *(NFR-5; D29 score 20, D32)*

**Acceptance Criteria:**

**Given** the cassette/fault third adapter (the mandatory third beyond narrowed-mock + real), **reusing Story 5.1c's stream-native cassette format** (no second cassette built)
**When** each recorded failure mode is replayed — disconnect / 429 / truncation / malformed tool-call / content-filter / retry-dup
**Then** the system degrades deterministically and **honestly — no fabricated output** (NFR-5), with a visible signal.

**Given** the anti-vacuous control (D32)
**When** a contract-violating mutant `ModelPort` adapter is injected
**Then** its **own conformance suite catches it** (the suite is mutation-tested), and the registry entry flips only when the mutant fails.

### Story 5.3: Context acquisition via the Local Daemon

As a Member,
I want the daemon to gather real context from my repos, URLs, shell, and mounted docs within the trust boundary,
So that AI suggestions are grounded in actual sources, not fabrication. *(FR-27)*

**Acceptance Criteria:**

**Given** the daemon's `AcquisitionPort` (bash output, URLs, git repos, + the filesystem source from Epic 4)
**When** context is acquired
**Then** it is **attributable to a source** (for Source Grounding, FR-8) and runs **within the team trust boundary** — sensitive context is not exported externally in self-hosted deployments.

**Given** the capability manifest (Epic 4)
**When** an acquisition is attempted
**Then** it is admitted only if its source is in the manifest (fail-closed); a source outside it is not acquired (the session-set intersection arrives in Epic 11).

**Implementation note (library-adoption fold, D47/D48):** the manifest admit/deny is the **ADR-B (D48) CLOSED typed allowlist** — a capability-manifest enum evaluated by `match`, **NOT a DSL** (REQUIRED by D33; `codex-execpolicy`/Starlark is reference-only). The daemon's capability execution runs **inside** the OS sandbox (bwrap/seccomp/Landlock) — both the typed authorizer and the sandbox Extract land in **new Story 5.3b** (`CapabilitySandboxPort`); this story's manifest-only bound is the policy the authorizer enforces.

### Story 5.3b: Daemon capability sandbox & typed authorizer (`CapabilitySandboxPort` + ADR-B)

As the platform team,
I want daemon capability execution confined inside an OS sandbox and admitted only by a closed typed allowlist,
So that a compromised or buggy capability cannot read or write outside the manifest, and the admit/deny decision has no DSL evaluator to audit. *(D5/D37/D40; architecture D47/D48; D33)*

> **NEW story (additive — recommended split from Stories 4.5/5.3).** The codex sandbox Extract is **M-effort, security-critical, and introduces the only new built port** (`CapabilitySandboxPort`) — too large to bury in a 4.5/5.3 AC. Forward-only: depends only on **earlier** Story 4.5 (read-only mount manifest) + Story 5.3 (daemon capability execution); requires nothing from a later epic and pushes no existing story later.

**Acceptance Criteria:**

**Given** the codex sandbox **Extract** — `codex-linux-sandbox` + `codex-sandboxing` + `codex-process-hardening` vendored into the feature-gated **`adapters/sandbox`** member behind the new daemon-internal **`CapabilitySandboxPort`** (exposed to the server via the existing `CapabilityExecutorPort`)
**When** the daemon executes a manifest-admitted capability
**Then** it runs **inside** bwrap + seccomp + Landlock (Linux v1 target), the vendored slice is **rama-free** (the `codex_network_proxy` hook is cut per D47/ADR-A → managed-proxy = no-op), and the ~20 vendored `codex-protocol` types + `codex-utils-absolute-path` carry their Apache-2.0 change-notice headers (the `license_header_notice` gate from 1.1a/1.1b covers them).

**Given** the **ADR-B (D48) closed typed allowlist authorizer** — an `application` guard before `AcquisitionPort`/`CapabilityExecutorPort` dispatch, evaluated by `match` (the D37 session-allowlist ∩ capability-manifest intersection, fail-closed)
**When** a capability dispatch is requested
**Then** it is admitted only on the intersection and the decision is a pure `match` (**no DSL — D33**), recorded as a D5 capability-execution event; an out-of-allowlist dispatch is **refused, fail-closed** (a positive control proves an in-allowlist call IS admitted, so the refusal is tested against a path that would otherwise admit).

**Given** the determinism boundary (D1/D3/D13/D29)
**When** the policy decision and the launched-process effect are examined
**Then** the policy `transform(request)->argv` is a **pure, deterministic decision** (recorded), the launched-process I/O is the expected **daemon-side D5 effect** (never on the replay path; the daemon never replays), and the daemon binary adopts **`codex-process-hardening`** for pre-`main` hardening (binary edge, no port).

### Story 5.4: Intelligence-tiered model routing & cost-as-facts

As the platform team,
I want acquisition routed to cheap models and digestion to frontier models, with every call's cost recorded,
So that the system controls spend by task type and per-session cost is auditable. *(FR-28; D28)*

**Acceptance Criteria:**

**Given** task-type routing (D28)
**When** work is dispatched
**Then** mechanical acquisition uses a cheap model/path and synthesis/judgment uses a frontier model, **independent of diverge/converge phase**.

**Given** cost-as-facts (`migrations/0006_cost.sql`)
**When** any model is invoked
**Then** its cost/usage (tokens, model id, price) is recorded as an **append-only fact** in `rust_decimal` (populating the Epic-1-reserved cost field); cost-aware routing reads the recorded cost projection (never a guess), and per-session cost is auditable.

**Implementation note (library-adoption fold, D47/D48):** routing stays **IdeaPot's own** (the vendored rustain `adapters/provider/{router,registry}` + `domain/models/router` are SKIPPED). The cost fact's **token split is sourced from the vendored `UsageInfo`** — present for all 3 providers (Anthropic msg_start + msg_delta; OpenAI final chunk via `stream_options.include_usage=true`; Ollama `prompt_eval_count`/`eval_count` on `done`), but **emission timing differs**, so the wrapper must **COALESCE the terminal Usage chunk** before stamping the cost fact. rustain's `pricing.rs` is a **price-side reference only**; the price/`rust_decimal` side stays IdeaPot's.

### Story 5.5: Context Curator — relevance-scoped, source-grounded, ACL-respecting context

As a Member,
I want the AI to see the right context for a change and never context I'm not entitled to,
So that suggestions land on target and the individual/shared boundary stays a permission boundary. *(FR-23, FR-24)*

**Acceptance Criteria:**

**Given** the minimal Context Curator
**When** it assembles context for the Synthesizer (Epic 6)
**Then** the context is **rooted in the Artifact's source references — fabricated context is excluded** — and it supplies a relevance signal usable by Weighted Consensus (FR-16), which may be coarse (section/topic match) in MVP.

**Given** the source-inherited access boundary (Epic 3, FR-26)
**When** context is assembled for a Member
**Then** context that Member is **not entitled to (per source ACLs) is never surfaced** to them via suggestions (FR-24).

### Story 5.6: Async Clarification Loop — detect, clarify, infer blast radius

As a Member,
I want ambiguous comments clarified before they affect the document,
So that nothing ambiguous reaches batch convergence and the AI confirms my true intent first. *(FR-4, FR-5, FR-6)*

**Acceptance Criteria:**

**Given** ambiguity detection (FR-4, model-based heuristic)
**When** a comment lacks clear intent or scope
**Then** it is marked `clarifying` (not `clarified`); a comment judged clear is marked `clarified` and is eligible for the next Round without a Clarification.

**Given** the Clarification Agent (FR-5)
**When** it replies on the thread
**Then** each Clarification is posted as an **Agent-attributed reply recorded in the DAG**, the comment leaves `clarifying` only on author confirmation (or an explicitly recorded decline), and the loop is **async and does not block other Members** — the agent reply carries a **machine-asserted epistemic-badge** (UX-DR5, neutral `◇`, never trust-teal).

**Given** Blast Radius inference (FR-6)
**When** a comment is clarified
**Then** its Blast Radius is computed and **shown before any Change Proposal is generated**, and the author can confirm or correct it.

**Given** the UJ-3 "Mina is heard" obligation (John) — **refit E5-verifiable** (readiness review 2026-06-22, John + Murat; the prior wording reached forward into the E6 proposal / E9 promotion path, which has no oracle inside E5)
**When** the author's clarification answer resolves intent
**Then** the answer is **recorded against its originating comment and attributed to that comment's identity** (author + comment id + timestamp), retrievable as a **first-class clarification record linked to its source comment** — the contributor's input is durably captured where it lives.
- *Positive:* an answered clarification yields a linked, attributed clarification record.
- *Negative (anti-vacuous control):* an answer with a missing/mismatched source-comment link is **rejected** — proving the link is load-bearing, not decorative.

**Forward-traceability obligation** — `TRACE-FWD[5.6 → 6.x → 9.2]`, a **checked cross-epic edge, not an E5 acceptance gate**: the clarification record MUST be promoted into the resulting proposal's causal/grounding chain. Verified where the subject actually exists — **E6** (the generated proposal carries the clarification-record id in its causal chain, Story 6.2) and **E9** (grounding-trace promotion, Story 9.2). **Differential gate:** a proposal built from a clarified comment shows the clarification id in its chain; a proposal from an unclarified comment does **not**. Registered in the Story-1.1b gate registry.

### Story 5.7: Comment-as-Prompt Generation

As a Member,
I want to ask the AI to draft into a region by addressing it in a comment,
So that I have an honest, traceable generation path whose output is always marked as a draft, never as truth. *(FR-43)*

**Acceptance Criteria:**

**Given** the two authoring paths (direct edit from Epic 3 + comment-as-prompt)
**When** I open a comment with `@ai` or `/draft`
**Then** the composer flips to generation mode (prompt-card, UX-DR15, "Tell the AI what to draft for this section…") and produces content into the target region as a distinct block — not a plain reply — via the D42 generation saga.

**Given** the honesty contract
**When** generated content lands
**Then** it carries the hueless **provenance-pill** (UX-DR16, "✦ AI draft · from {author}'s prompt", non-color accessible name) + a **machine-asserted badge**, is recorded as a **distinct generation event** traceable to the originating prompt-comment + author, and **replay re-reads the produced fact — never re-calls the model**.

**Given** maturity-gated routing consuming the D43 seam **read-only**
**When** generation targets a region
**Then** a `cold`/provisional region is populated directly and a `settled` region is routed to a change-proposal → vote — tested against a **golden synthetic-ratified-region fixture**, with the **Epic-8 → Story-5.7 schema-conformance back-edge** (Murat's condition: FR-44's real `RegionRatified` output must be byte-compatible with this fixture).

**Given** live generation streaming
**When** tokens stream to clients
**Then** they ride as **ephemeral `GenerationToken` frames** (no SSE `id:`), the AI-generating presence chip is a hueless `✦` (UX-DR17), and an **interrupted stream commits nothing** (the generation-specific instance of Epic 3's mid-token-no-commit property).
Story 3.2 owns the structural gate (ephemeral frames have no SSE `id:` or durable conversion); Story 5.7 owns the falsifiable behavioral differential: completed generation commits `GenerationProduced`, interrupted generation commits nothing.

---

## Epic 6: Batch Convergence — Proposals, Variants, Mediation & Grounding-Verify

The Synthesizer turns a Round of clarified comments into concrete, source-grounded, intent-faithful Change Proposals (a proposal that cannot show its grounding does not render — visible silence), lets the originating Member lock intent, surfaces conflicts as grounded Variants for pairwise comparison, and mediates with fact-grounded references. The grounding **verify**-predicate ships here, beside the trust contract it guards.

**FRs:** FR-7, FR-8, FR-9, FR-10, FR-11, FR-12, FR-29 *(verify-predicate)* · **NFRs:** NFR-3, NFR-5 · **UX-DR:** 4 (proposal/variant card), 8 (provenance lens), 33 (grounding trace, silence-is-a-feature)

### Story 6.0: Grounding data model & Source-Grounding value type

As the platform team,
I want the grounding data model defined before any proposal claims to be grounded,
So that "source-grounded" (Story 6.2) is built on a real type, not a forward reference to a later story. *(Resolves the 6.2 → 6.6 forward dependency, Amelia.)*

**Acceptance Criteria:**

**Given** the grounding value type (`grounding/model.rs` — the struct a proposal references)
**When** it is defined
**Then** it carries a Source-Grounding reference (resolvable source + claim locus) and the causal-chain linkage a proposal needs, available to Story 6.2 before 6.2 runs.

**Given** epic ordering
**When** 6.2 generates proposals
**Then** they reference this model directly — 6.6 then adds only the *verify-predicate* over it (no model re-definition), and 9.x the lifecycle transitions.

### Story 6.1: Open and collect a Convergence Round

As a Member,
I want to open a Round that batches all currently-clarified comments,
So that the system reacts in deliberate batches, never per-keystroke. *(FR-7)*

**Acceptance Criteria:**

**Given** a set of comments in mixed states
**When** a Member opens a Convergence Round
**Then** only comments in `clarified` state are included, and comments still `clarifying` are excluded and remain for a later Round.

**Given** the opened Round
**When** it is created
**Then** the `RoundOpened` event pins the decision rule + `PolicySlice` (Epic 2 / D6), and the included comment set is recorded.

### Story 6.2: Generate source-grounded, intent-faithful Change Proposals

As a Member,
I want the Synthesizer to turn my clarified comment into a concrete, evidence-backed Change Proposal that reflects my intent,
So that I can vote on a grounded edit, never a hallucinated or scope-expanded one. *(FR-8)*

**Acceptance Criteria:**

**Given** an actionable clarified comment
**When** the Synthesizer generates a Change Proposal (proposal-card, UX-DR4)
**Then** it carries **≥1 Source Grounding reference** and records the originating Comment(s)/Member(s) as its causal chain ("Grounded in N sources" · "Mina's comment caused this").

**Given** a proposal that cannot be grounded
**When** synthesis runs
**Then** it is **not emitted** — rendered as the calm silence-is-a-feature empty state ("Won't guess — add evidence to unblock", UX-DR33/29), never a fabricated proposal (NFR-5).

**Given** intent fidelity (FR-8 assumption)
**When** a proposal is produced
**Then** it expresses the confirmed author intent and **does not bundle unrequested adjacent edits** (no scope expansion beyond the clarified comment + confirmed Blast Radius).

**Given** the grounding model (Story 6.0) and the epistemic-badge render-contract (Story 1.6)
**When** a proposal renders
**Then** it references the 6.0 grounding type directly and shows its **epistemic-badge via the render-contract** (reuse, not a re-implementation — UX-DR5).

### Story 6.3: Lock in approved author intent

As the originating Member,
I want to lock a proposal's intent once it reflects what I meant,
So that downstream voting concerns adoption, not re-interpretation. *(FR-9)*

**Acceptance Criteria:**

**Given** a Change Proposal that reflects the originating Member's intent
**When** they lock it
**Then** the lock records the approving Member + approved context in the DAG, and downstream voting is about adoption, not meaning.

**Given** a locked proposal
**When** someone edits its intent
**Then** a **new proposal is required** — the lock is never silently mutated (distinct from FR-45 adoption authority).

### Story 6.4: Detect conflicts and generate Variants

As a Member,
I want conflicting comments surfaced as competing, independently-grounded Variants,
So that the system never silently picks a winner or merges incompatible intents. *(FR-10, FR-11)*

**Acceptance Criteria:**

**Given** two or more clarified comments/proposals that cannot all be satisfied
**When** conflict detection runs
**Then** the Conflict is surfaced with the conflicting items identified, and conflicting comments **do not silently produce a single merged proposal** (FR-10).

**Given** a detected Conflict
**When** the Synthesizer generates Variants (variant cards, UX-DR4)
**Then** each Variant is **independently Source-Grounded** and records which Conflict it addresses, ready for pairwise comparison (the pairwise vote is FR-14, Epic 7).

### Story 6.5: Fact-grounded mediation

As a Member,
I want the system to surface the verifiable evidence on each side of a conflict,
So that the team converges on facts, with no fabricated context and no engine-picked winner. *(FR-12)*

**Acceptance Criteria:**

**Given** a Conflict
**When** the mediation panel surfaces material
**Then** it presents the competing grounded positions side by side, rooted in input resources/references — **fabricated context is never presented** — and the engine picks no winner.

**Given** mediation content
**When** it is shown
**Then** it is recorded in the Provenance DAG.

### Story 6.6: Grounding verify-predicate (trust contract)

As a Member,
I want to verify that a proposal's grounding actually resolves and contains its claim,
So that "source-grounded" is a checked fact at the point it is claimed — never trust-laundered. *(FR-29 verify-predicate)*

**Acceptance Criteria:**

**Given** a grounding resource cited by a proposal (the Story-6.0 grounding model — this story adds **only** the verify-predicate over it)
**When** a Member verifies it
**Then** the verify-predicate confirms the cited source **resolves and actually contains the claim** (the machine verifiability floor, D10), and the result is recorded as a fact with its own epistemic status.

**Given** the trust-contract placement
**When** verification runs
**Then** it lives beside the proposal's grounding (Epic 5/6), not in a later epic — so a proposal never asserts grounding that was checked only afterward (the deprecate→replace *lifecycle* is Epic 9).

---

## Epic 7: Close-the-Loop — Voting, Consent & Ratification

The thesis-proof epic: a team votes from a finite budget, the consent / reasoned-objection rule decides (a pure fold over a pinned `RoundOpened`, 1p1v in v1), agreed changes apply while disputes carry over, and a contested region reaches explicit ratification — a changed, ratified document in the ledger. **Zero wall-clock, fully replayable**; no silence-as-consent path exists yet, so auto-converge-on-non-consent is structurally impossible here.

**FRs:** FR-13, FR-14, FR-15, FR-45, FR-17, FR-32 · **NFRs:** NFR-3, NFR-4 · **UX-DR:** 5 (epistemic-badge on applied content), 6 (vote-token), 7 (consensus-rail), 18 (ratify seal)

### Story 7.1: Finite Vote Budget

As a Member,
I want a finite vote budget I can concentrate to signal intensity,
So that I can express how much I care, not just yes/no. *(FR-15)*

**Acceptance Criteria:**

**Given** a per-Round Vote Budget (Session Config, default 5)
**When** a Member allocates votes (vote-token, UX-DR6)
**Then** concentrating budget on one item increases its weight contribution from that Member, remaining budget is visible and enforced (allocation cannot exceed it), and the budget resets at the start of each Round.

**Given** the budget value
**When** it is read
**Then** it comes from the pinned `RoundOpened` `PolicySlice` (Epic 2), not a live setting.

### Story 7.2: Vote on Change Proposals and Variants

As a Member,
I want to vote for/against proposals and pairwise among variants,
So that every vote resolves to a concrete change to the document. *(FR-13, FR-14)*

**Acceptance Criteria:**

**Given** a Change Proposal
**When** a Member votes for/against from their budget
**Then** the allocation cannot exceed remaining budget and each Vote is attributed and recorded in the DAG (with `round_id` + idempotency `vote_id` + a `(member, round)` uniqueness constraint, D12).

**Given** Variants of a Conflict
**When** a Member expresses pairwise preference
**Then** preferences resolve to a ranked/selected Variant per Conflict, and the selected Variant becomes the Change Proposal carried into apply/carry-over.

### Story 7.3: Consent / reasoned-objection decision rule

As a Member,
I want decisions made by consent with evidence weighted equally regardless of rank,
So that authority is the outcome — no one wins by title and no one is steamrolled. *(FR-45)*

**Acceptance Criteria:**

**Given** the pure decision service `decide(votes, pinned) -> { Passed | Failed | Pending }` (consumes the Epic-2 `PolicySlice`; never reads live ACL or wall-clock)
**When** a region's votes are folded
**Then** it ratifies/applies **only when the rule passes** (authority = outcome; any owner override is itself a recorded vote-equivalent act), eligibility is the **source-inherited fail-closed** snapshot (Epic 3; empty roster passes nothing), and every eligible vote carries **equal weight (1p1v)** in v1.

**Given** the consent discipline
**When** a reasoned objection stands
**Then** the region **cannot settle** until it is addressed or overruled, an overruled objection is **preserved as dissent** in the DAG, and the deadlock fallback is a **2/3 supermajority within quorum**.

**Given** the determinism mandate (7a)
**When** the rule runs
**Then** there is **no silence-as-consent path** (lazy consensus is Epic 8), the path reads **no clock** (CI asserts `ClockPort` usage = 0 in the 7a crate), and it is gated by `golden_consensus_log` (8 single-event mutation assertions) + the Postgres SSI conflict → re-decide contract.

### Story 7.4: Partial convergence — apply agreed, carry over disputed

As a Member,
I want agreed changes to apply immediately while disputes carry forward,
So that the team advances on what's settled without being blocked by what isn't. *(FR-17)*

**Acceptance Criteria:**

**Given** a Round close
**When** the system resolves items
**Then** an agreed Change Proposal is **applied to the Artifact** (the document body changes via a server-authoritative ContentBuffer delta) and a disputed item is **not applied and queued as Carry-Over** to the next Round.

**Given** convergence state (NFR-3)
**When** observed at any time
**Then** the system reports what is agreed, what is disputed, and what will apply this Round (consensus-rail, UX-DR7), and an applying span shows the calm "applying" state — not a speculative edit.

### Story 7.5: Section Ratification & Document Milestone

As a Member,
I want to explicitly lock in an agreed section and see the whole Artifact reach a ratified state,
So that convergence is a deliberate human act with a visible climax, recorded for archaeology. *(FR-32)*

**Acceptance Criteria:**

**Given** a section with all Change Proposals agreed/applied and no open disputes
**When** a Member triggers ratification
**Then** an explicit **`RegionRatified`** act (Manual cause; simple stable `RegionId` — split/merge is Epic 8) marks the section ratified — no-open-disputes is a **precondition, not the trigger** — shown as the calm earned trust-teal `✓ Ratified` seal (UX-DR18, color never the only cue), and recorded in the DAG.

**Given** all sections ratified
**When** the last one settles
**Then** the Artifact reaches the **Document Milestone (Ratified)** — the state SM-2 measures — and a single-hop provenance receipt is reachable from any applied paragraph (consented-by / applied-at).

**Given** quiet convergence
**When** a section looks settled
**Then** the system **invites** ratification ("Looks settled — lock this in?") rather than auto-flipping (UX-DR18). *(Reopen of a ratified section is Epic 8.)*

**Given** the trust loop must close inside Epic 7 — **before** any autonomy (Epic 8) — (Sally)
**When** an applied change lands
**Then** a **narrow per-apply revert** ("undo this applied region to its pre-apply state") is available (the full DAG time-travel lens stays Epic 10), and the applied content retains its **provenance-pill (UX-DR16) + epistemic-badge (UX-DR5)** with a single-hop receipt to source — so the loop *badge → propose → vote → apply → receipt → undo* demonstrably closes on one proposal here.

**Given** SM-2 ("≥1 artifact import→Ratified with zero Confluence/Teams round-trips") (John)
**When** the Document Milestone is reached
**Then** **SM-2 instrumentation is bound to this story** and a **minimal export is reachable from ratify** (the full audit export is Story 10.3) — so a ratified artifact is *shareable in-product*, not trapped into a round-trip.

---

## Epic 8: Sophistication & Timing — Lazy Consensus, Weighting & Region Maturity

Convergence for distributed async teams, where each new risk ships beside its mitigation: opportunity-based Lazy Consensus arrives **with its clock-freeze kill-switch**; the weighted-consensus fragility signal; region maturity with stable `RegionId` across split/merge (the maturity-seam writer); and localized reopen. Every auto-advance routes through the `AutoPolicy` seam, default-off.

> **Build-order invariant — kill-switch before autonomy (readiness review 2026-06-22, John + Winston + Murat).** Story **8.2**'s clock-freeze kill-switch must land and be **verified before** any self-advancing timer is enabled — both the lazy-consensus backstop and Story **8.1a**'s `RegionRatified{cause: AutoPolicy}` maturity producer; **8.1a is BLOCKED-BY 8.2**. The a/b story **numbers are deliberately kept as-is** — `8.1a`/`8.1b` are load-bearing cross-references (Story 3.3's `region_routing` seam-flip, the 5.7↔8.1b region-fixture back-edge, the Design Notes), so a renumber would ripple across two documents for a cosmetic gain. Ordering is therefore enforced **structurally** by the `freeze_before_autonomy` gate (below), not by the ordinal.

**FRs:** FR-16, FR-18, FR-36 *(mechanism)*, FR-44, FR-19 *(consumes FR-33)* · **NFRs:** NFR-3, NFR-4 · **UX-DR:** 6 (dual bar), 7 (fragile marker), 18 (settled treatment), 10 (automation-toggle mechanism), 29 (lazy-passed badge)

### Story 8.1a: Region maturity fold, RegionId & the routing-seam flip

As a Member,
I want regions to carry a cold/settled maturity derived from events, with settled regions protected from silent overwrite,
So that an agreed region is never quietly changed. *(FR-44)*

> **Build-order — BLOCKED-BY 8.2 (kill-switch before autonomy).** This story establishes the auto-advance *path* (the `AutoPolicy` cause variant + maturity dispatch). Its `RegionRatified{cause: AutoPolicy}` **producer must not be enabled** until Story 8.2's clock-freeze kill-switch is landed and verified. Enforced by the `freeze_before_autonomy` gate (fail-closed: an unknown freeze-state == `FROZEN`, never advance) — not by story numbering. See Story 8.2. *(Readiness review, 2026-06-22.)*

**Acceptance Criteria:**

**Given** region maturity as a **fold over the event log** (never a stored column; same discipline as epistemic status), keyed by a stable opaque `RegionId` (ULID, not a text offset)
**When** maturity is computed
**Then** it is `cold` (provisional) or `settled`, a region becomes `settled` only on a recorded `RegionRatified { cause: Manual | AutoPolicy }` act, and the **`AutoPolicy` cause variant ships now with its producer deferred** (additive v2, zero schema change).

**Given** the single shared append-time routing seam — **this story flips the Story-3.3 `region_routing` stub** from always-allow to maturity dispatch (one function for edits + generation, D43; never a retrofit)
**When** a change targets a region
**Then** `cold` lands directly (optimistic-version checked) and `settled` routes to a change-proposal → vote — and the **Story-5.7 schema-conformance back-edge holds**: this story's real `RegionRatified` output is byte-compatible with the **same golden fixture artifact** 5.7 owns (Murat's condition; not a second copy).

### Story 8.1b: Region split/merge lineage & history re-parenting

As a Member,
I want regions to split and merge with explicit maturity/vote inheritance and replay-stable history,
So that document structure evolves without losing identity or breaking deterministic replay. *(FR-44)*

**Acceptance Criteria:**

**Given** `RegionSplit { parent, [children] }` / `RegionMerged { [sources], result }` lineage events
**When** regions split or merge
**Then** each carries an explicit maturity/vote-inheritance rule (split inherits parent maturity; merge takes **max-friction = fail-safe toward `settled`**), and history re-parenting under merge **replays byte-identically** (the determinism gate is asserted here, where it is hardest).

### Story 8.2: Opportunity-based Lazy Consensus & clock-freeze kill-switch

As a Member,
I want silence to count as approval only after a confirmed opportunity to respond, and an honest pause that stops the clock,
So that an absent teammate is never lazy-passed behind their back, and I can freeze automation when needed. *(FR-18, FR-36 mechanism; consumes FR-33)*

**Acceptance Criteria:**

**Given** opportunity-based Lazy Consensus (FR-18; consumes Epic 3 Delivery Receipts)
**When** an item is lazy-approved on a Member's behalf
**Then** it requires (a) positive quorum (≥1 active approval) **and** (b) that Member's Opportunity Exhaustion — a **confirmed Delivery Receipt** + an elapsed active-window — with the wall-clock window (Session Config, default 12h) a **backstop**; if the backstop fires while delivery is **unconfirmed**, the item **defers/escalates — never lazy-passes**.

**Given** the "silence ≠ yes" gate, **reusing Epic 3's single `DeliveryFaultPort`** under the shared `delivery_fault_seam_shared` registry entry (no second fault adapter built; the entry's mutation reds both this gate and 11.2)
**When** delivery is dropped to a silent participant
**Then** the lazy window does **not** convert silence to consent — proven by a **differential positive control** (full delivery → converges; dropped delivery → does not), and an active dispute before finalization cancels the lazy approval.

**Given** the clock-freeze mechanism (FR-36; ships **beside** the risk it neutralizes) using the Story-1.3b `clock.freeze()` primitive, with a **discoverable freeze control** in this epic (an inline control on the consensus rail — a stop button the user can find at the moment of panic, not just code; Sally)
**When** a Member pauses convergence automation
**Then** the `session_director` emits no `TimerFired`/backstop `RoundClose`, the Opportunity-Exhaustion window **does not elapse** while paused (silence during a freeze is never approval, D16), manual actions continue, and a default 2h freeze auto-resumes — all via the `AutoPolicy` seam, **default-off**.

**Given** the freeze differential control (Murat — a "window doesn't elapse" gate false-greens without the positive arm), injecting `ClockPort`
**When** the window is advanced
**Then** the **un-frozen arm shows the window DOES elapse to a lazy-pass** and the **frozen arm shows it does NOT** — the freeze is proven against a window that otherwise elapses.

**Given** the build-order invariant **kill-switch-before-autonomy** (readiness review 2026-06-22, John + Winston + Murat) — this kill-switch must land/verify **before** any self-advancing timer (the lazy backstop here **and** Story 8.1a's `AutoPolicy` maturity producer; **8.1a is BLOCKED-BY 8.2**); story numbers are kept (the `8.1a`/`8.1b` ids are load-bearing cross-refs), so order is enforced structurally, not by ordinal
**When** a self-advancing timer (lazy backstop or `AutoPolicy` maturity advance) is wired
**Then** it takes the freeze-state as a **required injected input** (never an optional call it can forget), the gate-registry default is **fail-closed — an unknown/undeterminable freeze-state == `FROZEN` (no advance)**, and a **`freeze_before_autonomy` CI build-order meta-test reds if the maturity-advance / lazy-backstop symbol resolves in a build where the freeze seam is absent** — making wrong-order *unbuildable*, not merely discouraged. Registered in the Story-1.1b gate registry.

### Story 8.3: Weighted-consensus fragility signal

As a Member,
I want to see where high agreement hides thin evidence,
So that pseudo-consensus is visible and the door stays open for evidence-weighting later. *(FR-16)*

**Acceptance Criteria:**

**Given** the Weighted Consensus computation Σ(approval × weight)/Σ(weight) vs the Session Config threshold (default 75%)
**When** a section is evaluated
**Then** a high-naive / low-weighted item is flagged **fragile (pseudo-consensus)**, the dual bar (UX-DR6) shows naive vs weighted with an explicit divergence note, and the level + active threshold are displayed per section (consensus-rail fragile marker, UX-DR7).

**Given** the FR-45 reconciliation
**When** v1 decides pass/fail
**Then** this computation is the **fragility signal + the deferred explicit-weighting seam** — **not** the pass/fail gate (which stays consent / 1p1v, Epic 7) — and weighting is additive over the same fold (no new evaluator).

**Given** the float-deny gate (Murat — fixed-point only in the consensus/weight math, D11)
**When** an `f32`/`f64` is injected into the weighted computation
**Then** it is rejected (lint + an inject-float positive control proving the deny actually fires), so cross-platform replay never drifts.

### Story 8.4: Reopen for localized re-divergence

As a Member,
I want to reopen a settled section when new information arrives, scoped to just that section,
So that genuinely new evidence reopens a point without relitigating the whole Artifact. *(FR-19)*

**Acceptance Criteria:**

**Given** an applied/ratified section
**When** a Member reopens it
**Then** a new Round is created **scoped to that section** (not the whole Artifact), the region returns to `cold` (FR-44), and the Document Milestone is removed until re-ratified.

**Given** the reopen
**When** it occurs
**Then** the reopen event and its trigger are recorded in the DAG.

---

## Epic 9: Grounding Lifecycle

Keep the evidence base honest over time: a Member can flag a grounding resource deprecated — which requires proposing a replacement the team agrees to (reusing Epic 7 consensus) — and information surfaced in discussion is promoted to attributed grounding traces.

**FRs:** FR-29 *(deprecate→replace lifecycle)*, FR-30 · **NFRs:** NFR-3 · **UX-DR:** 33 (grounding decay)

### Story 9.1: Deprecate → replace grounding via consensus

As a Member,
I want to retire a stale grounding resource only by agreeing on a replacement,
So that the evidence base never silently rots and a deprecation is itself an accountable decision. *(FR-29 lifecycle)*

**Acceptance Criteria:**

**Given** a grounding resource in use (`grounding/lifecycle.rs`)
**When** a Member flags it deprecated
**Then** flagging **requires the Member to point to a replacement**, the team is notified, and the replacement is adopted **only on agreement** (reusing the Epic 7 consensus mechanism) — the deprecation, replacement, and resulting consensus all recorded in the DAG.

**Given** a proposal depending on a deprecated, not-yet-replaced resource
**When** it is viewed
**Then** it is **flagged** until the replacement is agreed (stale certainty = fabricated certainty, D10).

### Story 9.2: Capture comment-surfaced information as grounding traces

As a Member,
I want useful evidence raised in discussion to become first-class grounding,
So that knowledge surfaced in comments strengthens the proposals it supports, with attribution. *(FR-30)*

**Acceptance Criteria:**

**Given** information introduced in a Comment
**When** it is promoted to a grounding trace
**Then** it is recorded with **attribution to its originating Comment/Member** and linked to the Change Proposals/Artifact spans it supports.

**Given** the new grounding trace
**When** it is created
**Then** it is recorded in the Provenance DAG and is available to the verify-predicate (Epic 6) and the deprecation lifecycle (Story 9.1).

---

## Epic 10: Provenance DAG — Archaeology, Warnings & Export

The first-class third view and the Tier-1 moat: the keyboard-complete Provenance DAG canvas for multi-hop decision archaeology, the visible-but-non-blocking ignored-warning record, and tamper-evident audit export. The canvas lands late by design, but lineage has been captured at creation since Epic 5 — this renders a full cathedral over recorded data, never an empty one.

**FRs:** FR-21, FR-22, FR-31 · **NFRs:** NFR-2 (export integrity), NFR-6 (DAG a11y) · **UX-DR:** 9 (dag-node + canvas), 8 (DAG lens), 33 (ignored-warning visible)

### Story 10.1: Provenance DAG canvas & decision-archaeology traversal

As a Member,
I want to trace any ratified change back through its full causal chain on a navigable canvas,
So that I can answer "why is this the way it is?" — git blame for decisions. *(FR-21)*

**Acceptance Criteria:**

**Given** the first-class Provenance DAG canvas (UX-DR9, third view, using the Epic-1-reserved lens slot)
**When** a Member opens an applied change
**Then** they can reach its originating Comments, Variants, evidence, and Votes, for **any** historical decision in the session, and **every AI-derived node carries its epistemic tier as an always-on stamp** via the Story-1.6 render-contract (reuse, not re-implementation; lens-independent — the lens, UX-DR8, only changes emphasis).

**Given** accessibility (NFR-6)
**When** the canvas is used
**Then** it is **keyboard-complete** — arrow-pan, `+`/`-` zoom, `f` fit, node-focus traversal, and a focusable time-scrubber slider (←/→ step, Home/End, `aria-valuetext` timestamp) — honors `prefers-reduced-motion` (replay steps discretely), and carries a **text-alternative navigable list** with each entry's tier in text.

### Story 10.2: Record and surface Ignored Warnings

As a Member,
I want it recorded — without being blocked — when someone proceeds past a flagged concern,
So that accountability exists without coercion: the AI doesn't judge, the record speaks. *(FR-22)*

**Acceptance Criteria:**

**Given** a system-flagged concern (fragile consensus, deprecated grounding)
**When** a Member proceeds past it
**Then** an **Ignored Warning** is recorded (the flagged concern + proceeding Member + timestamp), **visibly** (UX-DR33), and the action is **not blocked** (record, not gate).

### Story 10.3: Preserve and export the Provenance DAG

As a Member or auditor,
I want to export the full decision graph without losing any causal link,
So that the provenance is a portable, tamper-evident system of record for audit and post-analysis. *(FR-31; NFR-2)*

**Acceptance Criteria:**

**Given** the full DAG for an Artifact (export route + `cli export`)
**When** it is exported
**Then** it is **machine-readable without loss of causal links**, reproduces the apply / carry-over / lazy-approve transitions (supports NFR-4), and **preserves attribution** (Members, Agents, evidence references).

**Given** tamper-evidence (NFR-2)
**When** an export is verified
**Then** the hash-chain + signed checkpoints + Rekor anchoring validate on raw bytes — no in-place edit/delete is undetectable.

---

## Epic 11: Session Control & Configuration

The per-session operations console: edit the Session Config with honest "applies next round" semantics (recorded as DAG amendments), surface and steer the convergence-automation pause/resume that Epic 8 implements, manage the Input & Source Set, and show cost & models as facts with an optional per-Round cost ceiling. An operations console, never a governance console.

**FRs:** FR-35, FR-37 *(surfaces FR-36)* · **NFRs:** NFR-3, NFR-5 · **UX-DR:** 25 (session-control view), 11 (config-control), 10 (automation-toggle surface), 23 (dashboard paused marker)

### Story 11.1: View and manage Session Config

As a Member,
I want one place to view and edit the session's convergence rules, with honest pinned-Round semantics and visible cost,
So that I can steer the session without hidden settings or surprise spend. *(FR-35)*

**Acceptance Criteria:**

**Given** the per-session control surface (`g ,`, UX-DR25 — an operations console, not a governance console)
**When** it presents the active Session Config
**Then** consensus threshold (75%), Vote Budget (5), and Lazy-Consensus window (12h) are read from the **same configuration the convergence math uses** (no parallel copy).

**Given** a rule edit (config-control, UX-DR11)
**When** a Member changes the threshold / budget / window
**Then** it takes effect from the **next** Round (the open Round is pinned and unaffected), confirms with **"applies next round — this round is locked,"** and is recorded as a **`ConstitutionAmended` amendment** in the DAG (Epic 2).

**Given** cost & models
**When** displayed
**Then** per-session cost is shown as a fact ("$2.41 this session · 18 calls", from Epic 5), and an **optional per-Round cost ceiling** — when an open Round's projected cost crosses it, automation **pauses** (via the Epic 8 `session_director`) and a flag is raised; the system **never fabricates a proposal to stay under budget** (NFR-5).

### Story 11.2: Convergence-automation pause/resume surface

As a Member,
I want a clear control and indicator for pausing convergence automation,
So that I can freeze the clock honestly and everyone can see it's held, not stalled. *(surfaces FR-36)*

**Acceptance Criteria:**

**Given** the automation-toggle (UX-DR10) surfacing Epic 8's clock-freeze mechanism
**When** automation is paused
**Then** a calm **hueless** held-state indicator shows "Auto-convergence paused — nothing will lazy-pass until you resume" + a countdown (never trust-teal "good" or conflict-red "error"), echoed on the workspace chrome, session row, and inbox (dashboard paused marker, UX-DR23).

**Given** the recorded pause
**When** it happens
**Then** it appears in the DAG and the "While You Slept" recap ("held — automation paused by Daniel"), never as a silent stall.

**Given** the frozen-window differential control (shares Epic 3's `DeliveryFaultPort`)
**When** it gates this surface
**Then** it proves the window **passes un-frozen** and **does not pass under freeze** (differential positive control), tied to the shared `delivery_fault_seam_shared` registry entry.

### Story 11.3: Manage the Input & Source Set

As a Member,
I want to manage the session's artifact versions and the sources the daemon may read,
So that acquisition is bounded to what we've authorized and access stays inherited from the source. *(FR-37)*

**Acceptance Criteria:**

**Given** the Input & Source Set (Artifact + versions, and the git/URL/bash/filesystem sources the daemon may read)
**When** it is configured
**Then** the configured set **bounds acquisition** — a source absent from the set is not acquired — admitted only on the **intersection of the session set ∩ the capability manifest** (Epic 4), fail-closed (completing the Epic-5 manifest-only bound).

**Given** access and versioning
**When** the set is viewed/changed
**Then** source-inherited ACL is shown **per input and read-only** (access is inherited, never redefined here, FR-26), re-importing the Artifact's source creates a **new version** (not a silent overwrite, FR-1/25), and changes to the set are recorded in the DAG.
