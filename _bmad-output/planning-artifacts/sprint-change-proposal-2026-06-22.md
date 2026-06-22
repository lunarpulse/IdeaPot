---
title: "Sprint Change Proposal — codex-rs + rustain Library-Adoption Fold"
date: 2026-06-22
author: Lunarpulse (via bmad-correct-course)
status: proposed
change_type: additive (no renumber of D1–D46 / Patterns P0–P8; no story delete/renumber)
scope_classification: Moderate (backlog/AC reorganization — one NEW story; PO/DEV handoff)
sources_of_truth:
  - _bmad-output/planning-artifacts/research/technical-library-adoption-plan-research-2026-06-22.md
  - _bmad-output/implementation-artifacts/investigations/rustain-modelport-reuse-investigation.md
supporting_inputs:
  - _bmad-output/implementation-artifacts/investigations/codex-crate-reuse-investigation.md
  - _bmad-output/planning-artifacts/architecture.md
  - _bmad-output/planning-artifacts/epics.md
artifacts_modified:
  - _bmad-output/planning-artifacts/architecture.md
  - _bmad-output/planning-artifacts/epics.md
---

# Sprint Change Proposal — codex-rs + rustain Library-Adoption Fold

## Section 1 — Issue Summary

**Trigger (planned, not a defect).** Two completed adoption studies decided *how* IdeaPot reuses external Rust code, and both end with an explicit hand-off to `bmad-correct-course` to fold their change lists into the binding docs:

1. **codex-rs adoption plan** (research doc §1–§6) — turns the codex-crate reusability matrix into a buildable plan: which crates to **extract / vendor-and-wrap / adopt-as-dep / reference-only / defer**, two resolved ADRs (A and B), port placement under D3/D11, and license hygiene.
2. **rustain ModelPort slice investigation** (now **COMMITTED**) — resolves the research §5/§6 "needs-its-own-investigation" gate to **VENDOR-AND-WRAP** the rustain `StreamingProvider` slice behind the existing `ModelPort`, with a bounded D2-provenance delta.

**This proposal is an ADDITIVE fold, not a re-derivation or re-grade.** The change lists are already written; this document records them as concrete, minimal edits to `architecture.md` and `epics.md`, confirms the determinism/port/license invariants, and applies them. No matrix grade is revisited and no disposition is re-decided.

**Evidence.** Research §6 ("Epics/Stories to update") = the codex change list. Investigation "Hand-off Brief" + "The D2-Provenance Delta" + "Cut Line" + "Story AC deltas" = the rustain change list. Both are quoted directly into the edits below.

---

## Section 2 — Impact Analysis

### 2.1 Epic Impact

| Epic | Impact | Reorder? |
|---|---|---|
| **Epic 1** (Foundation) | Story 1.1a/1.1b gain the `adapters/sandbox` + `adapters/llm` members, the third-party LICENSE/NOTICE scaffold, and a license/header CI check in the fail-closed gate registry. | No |
| **Epic 4** (Onboarding & Setup) | 4.2 adopt-as-dep `codex-keyring-store` + `age` reference; 4.3 vendor `codex-model-provider-info` catalog + reuse rustain `connectivity_probe()`; 4.5 + 4.6 gain cross-references (sandbox enforcement; rmcp rebuild). | No |
| **Epic 5** (Model-Saga & Generation) | 5.1a, 5.1c, 5.3, 5.4 gain implementation notes (D2 bundle assembly, stream-native cassette, ADR-B authorizer, UsageInfo token source). **One NEW story 5.3b** (daemon capability sandbox + typed authorizer) inserted between 5.3 and 5.4. | No |
| Epics 2, 3, 6–11 | Untouched. | No |

**Dependency flow is preserved (forward-only E1 → … → E11).** The new Story 5.3b depends only on **earlier** work — Story 4.5 (read-only mount manifest) and Story 5.3 (daemon acquisition / capability execution). It pushes **no** existing story into a later epic and requires nothing from a later epic. Existing IDs 5.4+ keep their numbers (5.3b is inserted, not a renumber).

### 2.2 Story Impact (current + future stories requiring changes)

- **1.1a / 1.1b** — crate-tree members + third-party scaffold + license/header gate registration.
- **4.2** — `codex-keyring-store` adopt-as-dep backend; `codex-secrets`/`age` D14 crypto-shredding **reference** (not a dep).
- **4.3** — vendor `codex-model-provider-info` (catalog; cut the codex-api types dep); reuse vendored `connectivity_probe()` as the `HealthProbePort` non-billable check (**AC2 gets easier**). Catalog ownership reconciled: `codex-model-provider-info` IS the catalog; rustain `model_catalog_cache` STUBBED; `ModelDescriptor.pricing_tier` reference-only.
- **4.5** — cross-reference: read-only mount manifest is enforced inside the daemon sandbox (Story 5.3b).
- **4.6** — rebuild `McpClientPort` on a CURRENT `rmcp` directly; preferred reference = rustain `adapters/mcp` (idiomatic rmcp-1.0); do NOT vendor `codex-rmcp-client`; invocation stays deferred (D41).
- **5.1a** — frozen utterance = an **IdeaPot-owned D2 bundle assembled from the vendored rustain provider stream**; vendor-and-wrap cut line recorded as the implementation approach (NO new story — 5.1a already IS ModelPort).
- **5.1c** — stream-native cassette records drained `BoxStream<StreamChunk>` deltas **plus** the assembled D2 bundle; panic-adapter / replay-re-reads-never-recalls preserved.
- **5.3** — admit/deny is the ADR-B (D48) closed typed allowlist (`match`, D33 — no DSL); daemon capability execution runs inside the sandbox (Story 5.3b).
- **5.3b (NEW)** — codex sandbox Extract + ADR-B authorizer + `codex-process-hardening` adopt-as-dep, behind `CapabilitySandboxPort`.
- **5.4** — routing stays IdeaPot's own; cost-fact token split sourced from the vendored `UsageInfo` (coalesce the terminal Usage chunk); rustain `pricing.rs` is price-side reference only.

### 2.3 Artifact Conflicts

- **architecture.md** — D31 port inventory + project structure + release boundary; decision ledger gains **D47/D48** (additive notes, ADR-A/ADR-B aliases); new "Third-party vendoring & NOTICE" subsection. **No edit reaches D45** (browser↔server SSE/POST transport) — all reuse lands daemon-side and D45 explicitly leaves the daemon↔server dial-out path unchanged. **Confirmed: nothing in this proposal touches D45.**
- **epics.md** — story ACs + implementation notes only; one new story; an additive note in the Epic Design Notes.
- **PRD** — **no conflict.** This adds *implementation substrate* behind ports that already satisfy FR-28/38/39/40/41/42/43. MVP scope unchanged.
- **UX** — **no impact.** All reuse is daemon-side/infrastructure; no screen, flow, or component changes.

### 2.4 Technical Impact (the invariants — explicitly affirmed)

- **Daemon-side, behind a port, OFF the replay path (D1/D3/D13/D29).** Every reused crate/slice is a daemon-side adapter behind a port; the daemon never replays. The codex sandbox's policy decision is a pure `transform(request)->argv` (`match`); the launched-process I/O is the recorded **D5 capability-execution event**. The rustain provider slice is a pure dial-out invoked only by the D34 saga; replay re-reads `UtteranceRecorded`/`GenerationProduced` and the **D29 panic-adapter makes a network call on the replay path structurally unrepresentable**.
- **rustain Deduction-2 guardrail.** IdeaPot owns the **D2 bundle canonical value-object in `domain`**; vendored rustain types (`StreamChunk`/`UsageInfo`/etc.) stay **adapter-internal** and NEVER cross into `domain`/ledger or define canonical bytes (D13 golden vectors stay IdeaPot's).
- **Only ONE new BUILT port: `CapabilitySandboxPort`** (daemon-internal, exposed to the server via the existing `CapabilityExecutorPort`). **`ModelPort` already exists** (rustain adds no port). **`EgressProxyPort` is a v2 SEAM NOTE only** (ADR-A) — not built in v1.
- **Dependency-flow / version reconciliation.** The rustain slice uses **reqwest 0.12 (rustls)** — dep-aligned with IdeaPot; it introduces **NO new version conflict** (contrast the rejected `codex-rmcp-client`'s reqwest 0.13 three-way pin). This **resolves the research §5/§6 rustain gate to vendor-and-wrap**. The codex sandbox Extract stays **rama-free** (ADR-A cuts the `codex_network_proxy` hook), keeping it M-effort with GREEN external deps (landlock/seccompiler/libc/globset/etc.).

---

## Section 3 — Recommended Approach

**Selected path: Option 1 — Direct Adjustment (additive ACs/notes) + one new story.** No rollback (nothing is built yet); no MVP review (scope unchanged). This is the lowest-risk path: it records already-decided plans as ACs before any story is built, so dev inherits the provenance contract and cut lines rather than discovering them mid-implementation.

### Sandbox-Extract story split — RECOMMENDATION: **SPLIT IT OUT** (lean: split)

The codex sandbox Extract is **M-effort, security-critical, and introduces the only new built port** (`CapabilitySandboxPort`). Burying it inside an existing AC (4.5 or 5.3) would (a) hide an M-effort item inside an S-effort story, (b) entangle the new-port conformance suite with unrelated acceptance criteria, and (c) make the fail-closed license/header gate harder to register cleanly. **Recommendation: create a dedicated Story 5.3b** ("Daemon capability sandbox & typed authorizer behind `CapabilitySandboxPort`") that owns the Extract + the ADR-B authorizer + `codex-process-hardening` + the third-party headers, with 4.5 and 5.3 carrying one-line cross-references. This honors the change-list instruction to "state the recommendation either way" — and the recommendation is to split.

**Effort / risk:** Story 5.3b = **M, security-critical** (clean seam, bounded ~20-type protocol slice, mature deps; two cost drivers per research §1.2 — re-host the `codex_core`-coupled landlock test on a thin exec harness, and cut the network-proxy hook). All other edits are **S** (notes/ACs). D2-gap design risk for the rustain slice is **Low–Medium**, the single Medium knob being sampling-params scope — already **PINNED** (record as-sent: temperature + max_tokens; do NOT mandate top_p/seed).

---

## Section 4 — Detailed Change Proposals (additive)

> Legend: each change is **additive** — it adds an AC, note, member, or ledger entry. Nothing is deleted or renumbered. Rationale and dependency-flow impact follow each group.

### 4.A architecture.md

**A1 — D31 port inventory (existing port list).** ADD `CapabilitySandboxPort` (daemon-internal OS-confinement wrapping the capability execution that `CapabilityExecutorPort` exposes; bwrap/seccomp/Landlock; the **one** new built port) and a note that `EgressProxyPort` is a deferred **v2 seam** (ADR-A, not built in v1).
*Rationale:* records the only new port; keeps the v2 egress-proxy as a documented seam. *Flow:* additive to D31; no decision renumber.

**A2 — Project structure (`crates/adapters` tree + release boundary).** ADD the feature-gated `sandbox` member (vendored codex sandbox cluster behind `CapabilitySandboxPort`, rama-free per ADR-A); ANNOTATE the existing `llm` member with the vendored rustain `StreamingProvider` slice (D2 bundle IdeaPot-owned). UPDATE the release boundary so the **daemon links `llm`+`acquisition`+`sandbox`, not `pg`**.
*Rationale:* both vendored slices land daemon-side; `llm` already exists, `sandbox` is new. *Flow:* additive; no other crate changes.

**A3 — Decision ledger: D47 (= ADR-A) and D48 (= ADR-B).** APPEND a new "Library-Adoption Reconciliation (2026-06-22)" subsection (mirrors the existing dated reconciliation subsections):
- **D47 (ADR-A)** — app-level typed-capability gating is the D5 outbound boundary for v1; the network-level egress proxy (codex network-proxy / rama, alpha) is **DEFERRED to v2** behind a NEW `EgressProxyPort` seam. Consequence: the sandbox Extract **cuts the `codex_network_proxy` hook** from vendored `codex-sandboxing` so the vendored slice stays **rama-free**. References the research doc.
- **D48 (ADR-B)** — the daemon capability authorizer is a **CLOSED typed allowlist** (capability-manifest enum, evaluated by `match`), **NOT Starlark**. **REQUIRED by D33** ("No DSL — no evaluator to audit") — D33 is the binding reason. Therefore `codex-execpolicy` is **REFERENCE-ONLY**. References the research doc; cites D33.
- Aliases "ADR-A"/"ADR-B" retained.
*Rationale:* additive notes; D1–D46 untouched. *Flow:* no renumber.

**A4 — "Third-party vendoring & NOTICE" subsection** (from research §4). COVERS **both**: codex **Apache-2.0** (verbatim `LICENSE`+`NOTICE` under `third-party/codex/`, per-file change-notice headers per §4(b), aggregated NOTICE in OSS *and* hosted/commercial distributions, keep Apache files Apache) **and** the **MIT** rustain slice in `adapters/llm` (preserve copyright + MIT text); plus per-vendored-crate **`MODIFICATIONS.md`** and a **`cargo-deny`/`cargo-about`** license + header CI guard folded into the Story-1.1b fail-closed gate registry.
*Rationale:* license hygiene for both vendored bodies of code. *Flow:* additive.

### 4.B epics.md

**B0 — Epic Design Notes** — ADD a fold-note recording the library-adoption reconciliation (D47/D48, vendored slices daemon-side behind ports off the replay path, the one new port `CapabilitySandboxPort`, forward-only flow unchanged).

**B1 — Story 1.1a** — ADD an AC block: `adapters/sandbox` and `adapters/llm` in the crate tree; the `third-party/codex/` (Apache-2.0 LICENSE+NOTICE) + rustain MIT LICENSE scaffold; a **license/header CI check registered fail-closed in the Story-1.1b registry** (a vendored file losing its header, or a missing NOTICE, reds CI).

**B2 — Story 1.1b** — ADD the `license_header_notice` gate to the explicitly-registered fail-closed entries.

**B3 — Story 4.2** — ADD implementation note: adopt-as-dep **`codex-keyring-store`** as the self-host OS-keyring `KeyStorePort` backend; **`codex-secrets`/`age` as the D14 crypto-shredding REFERENCE** (not a dependency).

**B4 — Story 4.3** — ADD two complementary deltas: (codex) vendor **`codex-model-provider-info`** as the model-capability catalog feeding tier routing + D2 model-id pinning (cut the codex-api types dep); (rustain) reuse the vendored **`connectivity_probe()`** as the `HealthProbePort` non-billable check (already implements the ✓/✗/○ FSM — **AC2 gets easier**). RECONCILE: `codex-model-provider-info` IS the catalog; rustain `model_catalog_cache` STUBBED; `ModelDescriptor.pricing_tier` reference-only (no double catalog).

**B5 — Story 4.5** — ADD cross-reference: the read-only mount manifest is enforced **inside** the daemon capability sandbox (new Story 5.3b, `CapabilitySandboxPort`).

**B6 — Story 4.6** — ADD note: rebuild `McpClientPort` on a **CURRENT `rmcp`** directly — NOT `codex-rmcp-client` (reqwest 0.13 three-way pin = hard blocker). Preferred reference = **rustain `adapters/mcp`** (idiomatic rmcp-1.0, separable, stdio-only, ~2–3h decouple); deprioritize codex-rmcp-client. Invocation stays deferred (D41).

**B7 — NEW Story 5.3b: "Daemon capability sandbox & typed authorizer (`CapabilitySandboxPort` + ADR-B)"** — inserted between 5.3 and 5.4. Owns: the codex sandbox **Extract** (`codex-linux-sandbox` + `codex-sandboxing` + `codex-process-hardening`) into the feature-gated `adapters/sandbox` behind `CapabilitySandboxPort`; **rama-free** per D47/ADR-A (cut the `codex_network_proxy` hook); vendor ~20 `codex-protocol` types (~90% reduction) + `codex-utils-absolute-path`; the **ADR-B (D48) closed typed allowlist authorizer** (application guard before `AcquisitionPort`/`CapabilityExecutorPort` dispatch, D37 intersection, evaluated by `match` — D33, no DSL); daemon capability execution runs **inside** bwrap/seccomp/Landlock; **`codex-process-hardening` adopt-as-dep** (daemon pre-`main` hardening); third-party Apache-2.0 headers + `MODIFICATIONS.md` registered fail-closed; **off the replay path** (pure policy decision recorded as a D5 event; daemon never replays).

**B8 — Story 5.1a** — ADD the implementation approach (NO new story — 5.1a already IS ModelPort): AC1's frozen utterance is an **IdeaPot-owned D2 bundle ASSEMBLED from the vendored rustain provider stream** — carries `provider_response_id` where available (Anthropic + OpenAI recoverable) and **HONEST-NULL for Ollama** (D8/D16); preserve the **raw wire `finish_reason`** alongside the collapsed enum. Redaction stays an app-layer pure transform **before** the call (canary unaffected). Record the vendor-and-wrap cut line.

**B9 — Story 5.1c** — ADD note: the stream-native cassette records the drained `BoxStream<StreamChunk>` deltas **plus** the assembled D2 bundle (incl. `provider_response_id`); the panic-adapter / replay-re-reads-never-recalls contract is preserved (the slice is off the replay path).

**B10 — Story 5.3** — ADD note: the manifest admit/deny is the **ADR-B (D48) closed typed allowlist** (evaluated by `match`, D33 — no DSL); daemon capability execution runs inside the sandbox (Story 5.3b).

**B11 — Story 5.4** — ADD the source-of-tokens note: the cost fact's token split comes from the vendored **`UsageInfo`** (present for all 3 providers; the wrapper must **COALESCE the terminal Usage chunk** — emission timing differs); rustain `pricing.rs` is price-side reference only. Routing stays IdeaPot's own.

---

## Section 5 — Implementation Handoff

- **Scope classification: Moderate** (backlog/AC reorganization — one new story, multiple AC additions; no fundamental replan).
- **Recipients:** Product Owner / Developer for the epics changes (new Story 5.3b enters the backlog; ACs updated); Architect sign-off is implicit (the plans are already architect-decided in the research/investigation docs).
- **Success criteria:** architecture.md + epics.md reflect every additive edit above; D1–D46 / P0–P8 unrenumbered; D45 untouched; the only new built port is `CapabilitySandboxPort`; the rustain slice's reqwest-0.12 alignment and Deduction-2 guardrail are recorded; dependency flow remains forward-only E1→E11.
- **REQUIRED FOLLOW-UP:** re-run **`bmad-check-implementation-readiness` (IR)** because epics changed (new story + AC deltas).
- **Parallel (already steered):** `bmad-create-story` for the rustain vendor-and-wrap mechanic and for Story 5.3b once ACs are corrected.

---

## Appendix — Invariant Confirmation Checklist

- [x] **Additive only** — no renumber of D1–D46 / Patterns P0–P8; determinism substrate untouched.
- [x] **No re-grade / no re-decide** — folds already-decided plans (codex matrix + rustain disposition).
- [x] **No story delete/renumber** — Story 5.3b inserted; existing IDs intact.
- [x] **Daemon-side, behind a port, off replay path** — D1/D3/D13/D29 honored for codex sandbox + catalog + leaves and the rustain provider slice.
- [x] **rustain Deduction-2 guardrail** — IdeaPot owns the D2 canonical bytes; vendored types adapter-internal.
- [x] **One new built port** — `CapabilitySandboxPort`; ModelPort already exists; rustain adds none; `EgressProxyPort` = v2 seam note.
- [x] **No version conflict** — rustain reqwest 0.12; sandbox rama-free; §5/§6 gate resolved to vendor-and-wrap.
- [x] **D45 not touched** — daemon↔server dial-out path unchanged.
- [x] **Forward-only dependency flow** — nothing reorders E1→E11 or pushes work into a later epic.
- [x] **Sandbox story-split recommendation stated** — lean: split out (Story 5.3b).
