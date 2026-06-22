---
stepsCompleted: [1, 2, 3, 4, 5]
inputDocuments:
  - _bmad-output/implementation-artifacts/investigations/codex-crate-reuse-investigation.md
  - _bmad-output/planning-artifacts/architecture.md
  - _bmad-output/planning-artifacts/epics.md
  - ../codex/codex-rs/ (Apache-2.0)
  - ../rustain/ (MIT)
workflowType: 'technical-research'
research_type: 'technical'
research_topic: 'Library-adoption plan for IdeaPot — codex-rs reuse + rustain feasibility'
research_goals: 'Turn the codex-rs reusability matrix into a concrete adoption + sequencing plan; run a lighter feasibility pass on rustain; resolve two flagged ADRs; confirm port placement under D3/D11; license hygiene; epics/stories to hand to correct-course.'
user_name: 'Lunarpulse'
project_name: 'IdeaPot'
date: '2026-06-22'
status: 'final'
title: 'IdeaPot Library-Adoption Plan (codex-rs + rustain)'
audience: 'architecture/engineering — handoff to bmad-correct-course'
---

# Research Report: IdeaPot Library-Adoption Plan

**Date:** 2026-06-22 · **For:** Lunarpulse · **Type:** Technical research (adoption + sequencing)

This document turns the completed **codex-rs reusability matrix** (`investigations/codex-crate-reuse-investigation.md`) into a concrete **HOW** — extraction sizing, dependency reconciliation, ADR resolutions, port placement, license hygiene — and runs a **lighter, fresh feasibility pass on `../rustain/`** (the user's MIT crate), ending in an adopt/vendor/investigate verdict. The matrix grades are treated as **settled direction and are not re-graded** — they are extended into a buildable plan.

---

## Research Overview & Method

- **Codex:** I did *not* re-grade. I ran the matrix's open Outcome-4 ("trace the exact `codex-protocol` slice the sandbox cluster imports") plus a full dependency-version sweep and resolved the two flagged ADRs. Evidence is file:line-cited from `../codex/codex-rs/` (subagent traces).
- **Rustain:** a fresh lightweight investigation (license, shape, ports, LLM abstraction, MCP/A2A, deps, determinism, maturity) sufficient to choose one of *adopt-directly / vendor-and-wrap / needs-its-own-investigation*.
- **Determinism guard applied throughout:** every reused crate is confirmed to sit **daemon-side, behind a port, off the replay path**. The architecture's replay-determinism contract is **D1** (drop→rebuild→byte-identical), **D3** (reducer purity), **D13** (golden-master + `reducer_version`), and the **D29 replay panic-adapter** (a network/clock/fs call on the replay path is *structurally unrepresentable*). The command's shorthand "D2 frozen-utterance / D11 byte-identical replay" maps to this cluster (note: in `architecture.md`, D11 is *deterministic numerics*; byte-identical replay is the D1/D13/D29 cluster — same intent, named precisely here).

> **Headline finding (new, reshapes the codex sizing):** the sandbox Extract is **not clean** — `codex-sandboxing` imports `codex_network_proxy::{NetworkProxy, …}` (`sandboxing/src/manager.rs:10`, `seatbelt.rs`), which transitively pulls the **`rama 0.3.0-alpha.4`** framework (~50 crates). To extract the sandbox cluster at **M effort and rama-free**, the managed-proxy hook must be cut from the vendored `sandboxing`. This decision *is* ADR-A. The OS-confinement value (bwrap + seccomp + Landlock) is fully separable from the egress-proxy value.

---

## 1. Codex-rs Adoption Plan

### 1.1 Per-crate adoption table

Grade column is **verbatim from the matrix** (source of truth). Port/effort/sequence/reconciliation are the new HOW. Effort key: **S** < 3 days · **M** ~1–2 weeks · **L** > 2 weeks.

| Crate (pkg) | Matrix grade | IdeaPot target crate · port | Effort | Dependency-reconciliation notes | Seq |
|---|---|---|---|---|---|
| `codex-process-hardening` | **Adopt-as-dep** | `daemon` composition root `main()` (pre-`main` hardening; **not** a port — a startup side-effect at the binary edge) | **S** | Leaf: **`libc` only**, 0 internal deps (`process-hardening/Cargo.toml`). No conflict. Vendor the 193 LOC rather than git-dep (avoids tracking codex churn). | **1** |
| `codex-keyring-store` | **Adopt-as-dep** | `adapters/keystore` · **`KeyStorePort`** (D24/D39) self-host OS-keyring backend | **S** | `keyring 3.6` + platform backends (secret-service/dbus, security-framework, windows-native). No HTTP/tokio/rustls conflict. GREEN. | **2** |
| `codex-execpolicy` | **Vendor-and-wrap ★** *(→ see ADR-B: I recommend Reference-only)* | `application` capability authorizer guard before `AcquisitionPort`/`CapabilityExecutorPort` dispatch (D37 intersection) | **S–M** | `starlark 0.14.2` pulls ~25 transitive crates (allocative, blake3, bumpalo, dashmap). No version conflict, but heavy + adds a DSL evaluator. **ADR-B recommends a closed typed allowlist instead, reading execpolicy as a reference.** | **3** |
| `codex-linux-sandbox` + `codex-sandboxing` + (`codex-process-hardening`) | **Extract ★** | `adapters/sandbox` (new feature-gated member) · **`CapabilitySandboxPort`** (new, daemon-internal) — wraps the actual capability execution that `CapabilityExecutorPort` exposes to the server | **M** | External deps GREEN (`landlock 0.4.4`, `seccompiler 0.5.0`, `libc`, `globset`, `which`, `regex-lite`, `dunce`, `url`, `serde`). **Must cut the `codex_network_proxy` import from `sandboxing` (ADR-A)** to stay rama-free. **Must vendor ~20 `codex-protocol` types** (~500–1000 LOC, ~90% reduction of the protocol crate) + `codex-utils-absolute-path`. | **4** |
| `codex-model-provider-info` | **Vendor-and-wrap** | `application`/`wire` model-capability **catalog** feeding **`ModelPort`** tier-routing (D28/FR-28) + D2 model-id pinning | **S** | Cut the `codex-api`/`codex-app-server-protocol` types deps; keep `schemars`/`serde`/`http` (`model-provider-info/Cargo.toml`). Pure metadata. | **5** |
| `codex-secrets` (`age`) | **Reference / Vendor-and-wrap** | Reference for `adapters/keystore` D14 per-subject crypto-shredding (**not** a landing crate) | **S (read)** | `age 0.11.1` (ChaCha20Poly1305 + x25519 + scrypt) + `rand 0.9`. No conflict. Partial fit (codex stores general secrets, not per-subject keys) → **reference the `age` usage, build IdeaPot's per-subject keying.** | **6** |
| `codex-network-proxy` (`rama`) | **Extract (strategic)** | *(Deferred)* future `EgressProxyPort` in `daemon` (ADR-A v2 defense-in-depth) | **L** | `rama 0.3.0-alpha.4` (8 rama crates, ~50 transitive). tokio/rustls majors *align* (1.52.3 / 0.23.36) but **alpha API churn on a security-critical path is a poor v1 bet.** Deferred. | **defer** |
| `codex-rmcp-client` | **Vendor-and-wrap OR Rebuild-on-`rmcp`** | `adapters/mcp` · **`McpClientPort`** (D41, invocation deferred) | **M** | 🔴 **BLOCKER if vendored:** explicit `reqwest = "0.13"` pin (`rmcp-client/Cargo.toml:31`) vs IdeaPot's `reqwest 0.12`; `rmcp 1.7.0` wants reqwest 0.13.4 while its own `oauth2 5` wants 0.12.28 — a 3-way conflict. **Rebuild on a current `rmcp` directly; do not vendor.** | **defer** |
| model-routing / `codex-api` / `codex-mcp` / `app-server-daemon` / shell-* | **Rebuild / Skip** *(matrix)* | n/a — rebuild against D2/D5 reading codex as reference | — | Welded to `codex-core`; import the wrong contract. No change from matrix. | — |

**Sequence rationale (what lands first, and why):** the two trivial leaves (**1 process-hardening, 2 keyring-store**) land first — zero coupling, they harden the daemon binary and stand up `KeyStorePort` that Epic-4 already needs. The **capability authorizer (3)** lands before the sandbox so the daemon's allow/deny decision exists before the OS-confinement that enforces it. The **sandbox Extract (4)** is the ★ high-value, highest-effort item and lands once the daemon capability-execution path is otherwise built. **model-provider-info (5)** and the **age reference (6)** are independent and can land any time after the scaffold. rmcp and rama are **deferred** behind their seams (D41 invocation-deferred; ADR-A v2).

### 1.2 Sandbox-cluster Extract — sizing detail (the matrix's open Outcome-4)

- **Surface:** `linux-sandbox` ~6.7k LOC + `sandboxing` ~5.0k LOC + `process-hardening` 0.2k LOC ≈ **~11.9k LOC**.
- **The exact `codex-protocol` slice** the cluster imports — ~20 distinct types, **not** the ~15k-LOC protocol crate (≈90% reduction). The leaf set to vendor:
  - `codex_protocol::error` → `CodexErr`, `Result`, `SandboxErr`
  - `codex_protocol::models` → `PermissionProfile`, `AdditionalPermissionProfile`, `FileSystemPermissions`, `NetworkPermissions`
  - `codex_protocol::permissions` → `FileSystemSandboxPolicy`, `FileSystemAccessMode`, `FileSystemPath`, `FileSystemSpecialPath`, `FileSystemSandboxEntry`, `FileSystemSandboxKind`, `NetworkSandboxPolicy`, `WritableRoot`, `ReadDenyMatcher`, `is_protected_metadata_name()`, `PROTECTED_METADATA_PATH_NAMES`
  - `codex_protocol::protocol` → `SandboxPolicy` (legacy), `WritableRoot`; `codex_protocol::config_types` → `WindowsSandboxLevel`
  - plus `codex_utils_absolute_path::AbsolutePathBuf` (small leaf).
  - Evidence: `linux-sandbox/src/{bwrap.rs:27-34, landlock.rs:8-11, linux_run_main.rs:29-31}`, `sandboxing/src/{manager.rs:11-16, policy_transforms.rs:1-12}`.
- **Clean decision/side-effect seam (confirms D5 placement):** `SandboxManager::transform(request) -> Result<SandboxExecRequest, …>` (`sandboxing/src/manager.rs:189`) is **pure policy→argv** (no syscalls); the *act* (`linux_run_main::run_main`, `landlock::apply_permission_profile_to_current_thread`, `launcher::exec_bwrap`) is the recorded **capability-execution side-effect** (D5 event), launched daemon-side. The policy decision is deterministic; the launched-process I/O is the expected daemon effect, never on the replay path.
- **Effort = M.** Favorable: clean seam, bounded protocol slice, mature deps. Two cost drivers: (a) **test coupling — `linux-sandbox/tests/suite/landlock.rs:3-6` imports `codex_core::exec::{…}`** (the single biggest risk — re-host tests on a thin exec harness, ~2–3 days), and (b) **cut the network-proxy hook** from `sandboxing` (ADR-A, ~1–2 days).
- **OS scope:** Linux is the v1 target (Landlock ABI v5 + seccomp + bwrap, all `#[cfg(target_os="linux")]`). `sandboxing` also carries a macOS Seatbelt path (~800 LOC) — vendor it but leave it dormant for a v1 Linux daemon.

---

## 2. The Two ADRs

### ADR-A — Outbound (D5) egress boundary: network-level proxy (rama) vs app-level typed-capability gating

**Decision: app-level typed-capability gating for v1; network-level egress proxy deferred to v2 as additive defense-in-depth behind an `EgressProxyPort` seam.**

| | App-level typed-capability gating (chosen v1) | Network-level egress proxy (`codex-network-proxy`/rama) |
|---|---|---|
| Mechanism | `AcquisitionPort`/`CapabilityExecutorPort` dispatch admitted only on **session-allowlist ∩ capability-manifest** intersection, fail-closed (already D5/D37/D40) | SOCKS5 + MITM-CA egress allowlist enforced at the wire |
| Strength | Strong for IdeaPot's *typed* capability model (no `bash $STRING`) | **Strictly stronger** — also catches a compromised capability exfiltrating to a non-allowlisted host |
| Cost/risk | ~0 new deps; reuses the architecture's existing boundary | `rama 0.3.0-alpha.4`: ~50 crates, **pre-release API churn on the security path**; couples sandbox extraction to rama |
| Determinism | Decision recorded as a D5 capability event; off replay path | Same, but the proxy is a heavy stateful adapter |

**Why:** IdeaPot **already chose** app-level typed gating as the D5 boundary (no `bash $STRING`, typed capability-id + structured args, D37 intersection, D40 read-only canonicalized mounts), and the **OS sandbox (bwrap+seccomp+Landlock) already confines** the worker. The proxy is **additive**, not a replacement — and `rama` is alpha. Putting a pre-release framework on the egress-enforcement path is the wrong v1 risk. **Concrete consequence:** cut the `codex_network_proxy` import from the vendored `sandboxing` (replace the managed-proxy hook with `None`/no-op) so the **sandbox Extract stays rama-free and M-effort**. Record a v2 `EgressProxyPort` ADR-revisit; revisit when (a) a concrete egress-exfiltration threat is in scope, or (b) `rama` reaches a stable release.

### ADR-B — Policy language: import Starlark (via `execpolicy`) vs a typed closed allowlist

**Decision: a closed, typed Rust allowlist (capability-manifest enum, evaluated by `match`) for v1; read `execpolicy` as a reference for argv-prefix/argument-validation patterns. Do not import Starlark.**

| | Typed closed allowlist (chosen) | Starlark via `codex-execpolicy` |
|---|---|---|
| Fit to D5 scope | IdeaPot's capability set is **narrow** (typed capability-id + structured args, read-only mounts, git/URL/bash/fs acquisition) — a closed enum covers it | Built for the *wide* problem: validating *arbitrary shell commands* by argv prefix rules — largely out of scope since D5 forbids `bash $STRING` |
| Auditability | Interpretation is a `match`; nothing to fuzz | A branching evaluator in the security-critical daemon path |
| Architectural consistency | Matches **D33.b** ("interpreter total & bounded, non-Turing-complete") and **D33's explicit "No DSL — if there is no evaluator, there is no evaluator to audit."** | Re-imports a DSL/evaluator — *philosophically against the constitution-engine discipline* |
| Weight | 0 new transitive deps | `starlark` ⇒ ~25 transitive crates into the daemon |

**Why:** D33 is load-bearing and explicit that policy is **closed SHAPE enums + parameter data, never a DSL.** Importing Starlark for the capability allowlist would re-introduce exactly the evaluator that discipline rejects, into the *security-critical* daemon path, for a capability set narrow enough to express as a closed enum. **Grade consequence (flag for correct-course):** this resolves the ADR the matrix deferred and effectively moves `codex-execpolicy` from *Vendor-and-wrap ★* to **Reference-only** — consistent with the matrix's own Side-Finding ("weigh vs a simpler typed-allowlist") and parenthetical ("Design import: adopts Starlark as policy language"). The grade itself is unchanged in the matrix; the *adoption decision* the grade was conditioned on now resolves to Reference.

---

## 3. Port Boundaries — D3/D11 placement confirmation

Every reused artifact sits **daemon-side, behind a port, off the replay path.** Confirmed per item:

| Reused artifact | IdeaPot port / placement | On replay path? | Recorded as |
|---|---|---|---|
| process-hardening | `daemon` `main()` startup hardening (binary edge, no port) | No (daemon never replays) | n/a (process init) |
| keyring-store | `adapters/keystore` → **`KeyStorePort`** | No | secret never an event; *probe results* are facts (D39) |
| sandbox cluster | `adapters/sandbox` → **`CapabilitySandboxPort`** (daemon-internal), exposed to server via existing **`CapabilityExecutorPort`** | No | launched-process effect = D5 capability-execution event |
| capability authorizer (ADR-B) | `application` guard before `AcquisitionPort`/`CapabilityExecutorPort` dispatch (D37 intersection) | No | admit/deny decision recorded; pure `match` |
| model-provider-info | `application`/`wire` catalog feeding **`ModelPort`** routing | No (pre-call decision) | chosen model-id frozen into the D2 bundle |
| secrets/age | reference for `adapters/keystore` (D14 shred keys) | No | n/a (reference) |
| network-proxy (v2) | future `EgressProxyPort` in `daemon` | No | egress decision = capability event |
| rmcp-client → rebuild | `adapters/mcp` → **`McpClientPort`** (D41 deferred) | No | future tool result = machine-asserted utterance (D2/D8), redacted (D14), sanitized (D35) |

**`CapabilitySandboxPort` is the one genuinely new port.** Everything else maps onto ports already in the D31 inventory. The daemon remains the credential-less thin worker (D18); none of these touch `domain`, so the wasm-clean `web` build and the reducer-purity lint (Pattern 0) are untouched.

---

## 4. License Hygiene (Apache-2.0 from codex)

codex-rs is **Apache-2.0 with a top-level `NOTICE`** (matrix Finding 1). Apache-2.0 ↔ IdeaPot's MIT-core + commercial + self-hosted model is compatible (permissive, patent grant is a plus, no copyleft). Required steps for any **extracted/vendored** code:

1. **Create `third-party/codex/`** holding a verbatim copy of codex's `LICENSE` (Apache-2.0) **and `NOTICE`**. Vendored crate dirs (`adapters/sandbox`, the vendored `codex-protocol` slice) live under or reference it.
2. **Retain original copyright headers** in every vendored file. Apache §4(a): keep the license; §4(c): retain all copyright/patent/attribution notices in the source.
3. **State changes** — Apache §4(b) requires modified files to "carry prominent notices stating that You changed the files." Add a header (`// Vendored from openai/codex (Apache-2.0); modified for IdeaPot — see MODIFICATIONS.md`) and keep a per-vendored-crate **`MODIFICATIONS.md`** (cut deps, removed proxy hook, vendored protocol slice, renamed, etc.).
4. **Aggregate NOTICE** — Apache §4(d): if the original work ships a NOTICE, derivative distributions must include a readable copy of its attribution notices. Surface codex's NOTICE content in IdeaPot's distribution NOTICE / third-party-licenses output (both OSS tarball **and** the commercial/hosted image).
5. **Keep Apache files Apache** — do **not** relicense vendored Apache source to MIT; keep them in a clearly-marked vendored dir under their own terms. IdeaPot's own crates stay MIT; the combined work ships under IdeaPot's terms with the Apache portions retaining their license.
6. **CI guard (recommend):** a `cargo-about`/`cargo-deny` license check + a test that fails if a vendored file loses its header — fold into the Story-1.1b fail-closed gate registry.

**rustain** is the user's own **MIT** crate → if adopted as a path/git dep, only preserve its `LICENSE` + copyright (trivial). If vendored, copy its MIT `LICENSE` into the vendored dir.

---

## 5. Rustain — fresh feasibility pass & verdict

**Evidence (file:line from `../rustain/`):** MIT (`Cargo.toml:7`), edition 2024, MSRV 1.91, **single crate ~157k LOC, v0.1.2 alpha**, last touched ~2026-06-22. **27 `#[async_trait]` dyn-compatible port traits** (`src/domain/ports/mod.rs`). LLM core = **`StreamingProvider`** (`src/domain/ports/provider.rs:36`: `stream_completion → BoxStream<StreamChunk>`, `abort`, `health_check`, `connectivity_probe`, `list_models`, `provider_descriptor`). **4 providers** (Anthropic, OpenAI, Ollama, OpenAI-compatible→Gemini/OpenRouter). Pure reducer (`src/domain/services/reducer.rs`: "No tokio, no I/O", `reduce(state, chunk, &dyn Clock) -> ChunkAction`) with an injected **`Clock`** trait (`src/domain/clock.rs:46`). Deps **align with IdeaPot** (tokio 1.50, reqwest 0.12, rmcp 1.0, rustls via reqwest, serde_json) — **no git deps, no `[patch]`**. 201 test files + 249 inline-test sources, clean `cargo build --lib`.

**Three findings that gate the verdict:**
1. **D2 provenance gap (the same gap codex has).** `StreamChunk` captures `model_id` (in options), `finish_reason` (`StopReason`), and a `Usage` variant — but **not `provider_response_id`** and **does not wire token→cost**. IdeaPot's D2 bundle (`provider_response_id`, `finish_reason`, token usage/cost, `canonical_hash`) is **not** capturable as-is; `ModelPort` must add it.
2. **tokio-in-"domain" seam — but it lands in IdeaPot's *application*, not its pure domain.** rustain's domain uses `tokio::sync` (`RwLock`/`broadcast`/`oneshot`/`mpsc`) in port signatures and `ApprovalRuntime` (`src/domain/services/approval_runtime.rs:15`). IdeaPot's ports live in **`application`** (tokio/async-trait allowed), so this maps cleanly — rustain's "domain" ≈ IdeaPot's **application layer**, *not* IdeaPot's pure `domain`. The genuinely pure part (the reducer) is already tokio-free.
3. **Scope reality:** MCP is **client-only on `rmcp 1.0`** (older than codex's 1.7); **A2A is README-claimed but absent in code** (roadmap only); 157k LOC is far more than the reuse-worthy slice (`provider.rs` + `stream.rs` + `completion.rs` + `adapters/{anthropic,openai,ollama}`).

**Verdict: needs-its-own-investigation — *with a strong steer*.** The **`StreamingProvider` + 4-adapter slice is a clear vendor-and-wrap target for `ModelPort`** and could be fast-tracked. But committing **the whole 157k-LOC alpha crate** (MCP, skills, sessions, channels, approval runtime, A2A-that-isn't) without the same crate-by-crate forensic grading codex received would be inconsistent and risky. The specific unknowns that justify a dedicated `bmad-investigate` pass before commitment:
- Does `UsageInfo` carry the input/output token split needed for D28 cost-as-facts, and can `provider_response_id` be threaded from each adapter's wire response?
- How much of the 157k LOC does the provider slice actually drag (session/profile/approval coupling) once extracted?
- MCP-client maturity on `rmcp 1.0` vs IdeaPot standardizing on a current `rmcp` (and whether rustain's MCP client is the better reference than codex's for `McpClientPort`).
- The A2A gap: confirm it is roadmap-only and excluded from any v1 reuse.

> **Practical recommendation:** scope the dedicated rustain IN narrowly to the **ModelPort slice** (provider trait + 4 adapters + the D2-provenance delta) rather than the whole crate. That investigation is small and high-leverage; the rest of rustain is out of scope for IdeaPot v1. Because it is the user's own MIT crate, *adopt-as-path-dep for the slice* may well be the IN's outcome — but the D2 gap must be designed first.

---

## 6. Epics / Stories to update (handoff to `bmad-correct-course`)

Concrete edits to fold the chosen crates into `architecture.md` + `epics.md`. None changes the determinism substrate; all are daemon-side adapters behind ports.

- **`architecture.md` — D31 port inventory + project structure:** add **`CapabilitySandboxPort`** (daemon-internal, behind `CapabilityExecutorPort`) and a new feature-gated **`adapters/sandbox`** member. Add a "Third-party (Apache-2.0) vendoring & NOTICE" subsection (§4 here). Record **ADR-A** (app-level gating v1; `EgressProxyPort` v2 seam) and **ADR-B** (typed allowlist; execpolicy reference-only) in the decision ledger as additive notes.
- **Story 1.1a (Workspace scaffold):** add `adapters/sandbox` to the crate tree + the `third-party/codex/` LICENSE/NOTICE scaffold + a `cargo-deny`/header license CI check (register in the **Story 1.1b** fail-closed gate registry).
- **Story 4.1 / 4.2 (Onboarding · KeyStorePort):** note **adopt-as-dep `codex-keyring-store`** as the self-host OS-keyring backend; **`codex-secrets`/`age` as the D14 crypto-shredding reference** for the per-subject shred keys (Story 4.2's KMS/age-encrypted custody).
- **Story 4.3 (Provider config · HealthProbePort):** **vendor `codex-model-provider-info`** as the model-capability catalog feeding tier routing + D2 model-id pinning (cut the codex-api types dep).
- **Story 4.5 (Read-only host mounts) + Story 5.3 (Daemon acquisition):** these are where the **sandbox Extract** and the **typed capability authorizer (ADR-B)** land — the daemon's capability execution should run **inside** the bwrap/seccomp/Landlock sandbox. Consider a **new dedicated story** ("Daemon capability sandbox behind `CapabilitySandboxPort`") under Epic 4/5 — the Extract is M-effort and security-critical, too big to bury in an AC.
- **Story 4.6 (MCP servers & skills):** record that **`McpClientPort` is rebuilt on a current `rmcp` directly — NOT `codex-rmcp-client`** (the `reqwest 0.13` 3-way conflict is a hard blocker); rustain's MCP client (`rmcp 1.0`) and codex's are *references*, not deps.
- **Story 5.1a/5.1c + 5.4 (ModelPort · routing):** record **rustain's `StreamingProvider` + 4 adapters as the vendor-and-wrap candidate for `ModelPort`**, *gated on its own narrow investigation*; explicitly flag the **D2 provenance gap** (`provider_response_id`, token→cost) that `ModelPort` must add over whatever is adopted (applies whether the adapters come from rustain or are built fresh).
- **`daemon` main (cross-cutting):** **adopt-as-dep `codex-process-hardening`** in the daemon binary's pre-`main` hardening.

---

## 7. Bottom line

- **Codex:** reuse it for the two things it is uniquely good at and IdeaPot is not — **OS sandboxing** (Extract `linux-sandbox`+`sandboxing`+`process-hardening`, M, behind `CapabilitySandboxPort`, **rama-free per ADR-A**) and two **trivial leaves** (`process-hardening`, `keyring-store`, S). **Vendor** `model-provider-info` (S). **Reference** `execpolicy`/Starlark (ADR-B → typed allowlist) and `secrets`/`age` (D14). **Defer** `network-proxy`/rama (ADR-A v2) and `rmcp-client` (rebuild on current `rmcp`; the `reqwest 0.13` conflict blocks vendoring).
- **Dependency reconciliation is mostly clean** — codex's workspace already pins edition 2024, tokio 1.x, rustls 0.23, reqwest 0.12, axum 0.8, sqlx 0.9, matching IdeaPot. The only real conflicts are **isolated to the deferred crates** (reqwest 0.13 in rmcp-client; rama alpha in network-proxy). Nothing on the adopt/extract path conflicts.
- **Rustain:** **needs its own (narrow) investigation** before commitment — scoped to the **ModelPort provider slice + the D2-provenance delta**, not the 157k-LOC whole. Strong steer that the slice is vendor-and-wrap-worthy (likely adopt-as-path-dep, MIT, deps aligned), but the D2 gap and extraction coupling are real unknowns.
- **All placements honor D3/D11:** every reused crate is a daemon-side adapter behind a port, off the replay path; the one new port is `CapabilitySandboxPort`.

**Next:** run `bmad-correct-course` with §6 as the change list to fold these into `architecture.md` + `epics.md`; open a narrow `bmad-investigate` on the rustain ModelPort slice in parallel.
