# Investigation: codex-rs Crate Reuse Assessment for IdeaPot

## Hand-off Brief

1. **What happened.** Exploration case (no defect): graded ~20 crates of the external `codex-rs` workspace (OpenAI Codex, Apache-2.0) for reuse in IdeaPot's Rust daemon/sandbox, LLM model-routing, and MCP layers.
2. **Where the case stands.** Evidence perimeter mapped (per-crate manifests + non-determinism sweep, evidence-graded). Core finding: codex's reusable value is concentrated in the **OS-sandbox + policy-engine** crates (hardest to build, least coupled to codex-core); the **model-routing + MCP** crates are either thin orchestration over the `codex-core` god-crate (rebuild) or thin wrappers over external crates IdeaPot should adopt directly (`rmcp`, `reqwest`, `similar`). Both hypotheses resolved.
3. **What's needed next.** Optional Outcome 4 — trace the exact extraction boundary of the sandbox cluster (`linux-sandbox`+`sandboxing`+`process-hardening` + their `codex-protocol` slice) to size the vendoring effort precisely. Otherwise the matrix below is the deliverable; route to `bmad-technical-research` to turn it into an adoption plan, or `bmad-correct-course` to fold grades into architecture.md/epics.md.

## Case Info

| Field            | Value                                                                                          |
| ---------------- | ---------------------------------------------------------------------------------------------- |
| Ticket           | N/A                                                                                            |
| Date opened      | 2026-06-22                                                                                     |
| Status           | Concluded (2026-06-22) — direction settled; only effort-sizing (Backlog #7) left open          |
| System           | Linux 6.18 (Manjaro); Rust edition 2024; investigation target is `../codex/codex-rs/`          |
| Evidence sources | codex-rs source + Cargo manifests (subagent JSON sweep); IdeaPot architecture.md               |

## Problem Statement

IdeaPot's architecture (complete, 8/8 steps) mandates a Rust core engine + local daemon. This case scopes **codex-rs** only (rustain is a separate, later thread). Goal: a per-crate reusability grade for three layers — (1) daemon/capability-worker + sandbox; (2) LLM model-routing; (3) MCP — graded on responsibility, coupling, license, and non-determinism vs IdeaPot's D3 (reducer purity) / D11 (byte-identical replay).

**Re-framed determinism test (important):** None of these crates belong in IdeaPot's pure reducer (D3). They all live in the **daemon / adapter layer** behind ports, where outbound I/O is expected and the *result is frozen as an event* (D2). So the real test is not "is the crate pure?" but **"is its I/O cleanly seamable behind an IdeaPot port, or is it tangled through codex-core?"** Non-determinism only disqualifies a crate if it would sit on the replay path — which none of these do.

## Evidence Inventory

| Source                                   | Status    | Notes                                                                                          |
| ---------------------------------------- | --------- | ---------------------------------------------------------------------------------------------- |
| codex-rs workspace Cargo.toml            | Read      | Apache-2.0 + edition 2024 (`codex/codex-rs/Cargo.toml:123,128,129`)                            |
| codex top-level LICENSE + NOTICE         | Read      | Apache-2.0; NOTICE present → attribution obligation on vendoring                                |
| Per-crate Cargo.toml `[dependencies]`    | Read      | 20 crates swept; internal-dep graph + hub frequency captured (Finding 3)                        |
| codex-rs crate source (non-determinism)  | Read      | clock/RNG/net/fs sweep across 20 crates (Finding 4)                                             |
| IdeaPot architecture.md (D2/D3/D5/D11)   | Read      | Decisions summarized in Problem Statement                                                       |
| IdeaPot project-context.md               | Missing   | Does not exist; not blocking                                                                    |
| Exact line-by-line extraction boundary   | Partial   | Hub coupling known; precise `codex-protocol` slice for sandbox cluster not yet traced (Outcome 4)|

## Investigation Backlog

| #  | Path to Explore                                                  | Priority | Status | Notes                                                              |
| -- | --------------------------------------------------------------- | -------- | ------ | ----------------------------------------------------------------- |
| 1  | Confirm exact crate names / reconcile dirs                      | High     | Done   | `model-provider`+`codex-api` exist; `codex-mcp`=client integ, `rmcp-client`=protocol client, `mcp-server`=standalone server |
| 2  | Daemon/sandbox group coupling + determinism                    | High     | Done   | See matrix; sandbox cluster is the high-value, bounded-coupling find |
| 3  | Model-routing group coupling + determinism                     | High     | Done   | `model-provider` pure but 11 internal deps = whole codex model stack |
| 4  | MCP group coupling + determinism                               | Medium   | Done   | Real substance is external `rmcp`; codex MCP crates entangled to core |
| 5  | Non-determinism sweep                                          | High     | Done   | net/clock concentrates in model+daemon; sandbox/policy eval pure/fs-bounded |
| 6  | Identify entanglement hub crates                              | High     | Done   | `codex-protocol` (12×) dominant; then utils-absolute-path (8×), login (6×), api/exec-server (5×) |
| 7  | (Optional) Trace exact `codex-protocol` slice for sandbox cluster | Medium | Open   | Sizes the vendoring effort for the recommended extract             |

## Timeline of Events

| Time       | Event                                                            | Source                        | Confidence |
| ---------- | --------------------------------------------------------------- | ----------------------------- | ---------- |
| 2026-06-22 | Case opened; stronghold = Apache-2.0 + members confirmed         | `codex/codex-rs/Cargo.toml`   | Confirmed  |
| 2026-06-22 | Perimeter mapped: 20-crate manifest + non-determinism sweep      | subagent JSON (cited inline)  | Confirmed  |

## Confirmed Findings

### Finding 1: codex-rs is Apache-2.0, edition 2024, single workspace

**Evidence:** `codex/codex-rs/Cargo.toml:128` (`edition = "2024"`), `:129` (`license = "Apache-2.0"`); top-level `codex/LICENSE`; `codex/NOTICE` present.

**Detail:** Permissive, compatible with IdeaPot's OSS-core + commercial + self-hosted model and rustain's MIT. Vendoring/extraction obligation: retain license + preserve NOTICE + note modifications; patent grant is a plus. No copyleft.

### Finding 2: All named candidates exist; names reconciled

**Evidence:** subagent name_reconciliation + members list.

**Detail:** `model-provider`→`codex-model-provider` (dir `model-provider/`); `codex-api` real; `model-provider-info`→`codex-model-provider-info`. MCP trio: **`mcp-server`** = standalone MCP *server* (uses `rmcp`); **`rmcp-client`** = the RMCP *protocol client* (OAuth2 + stdio transport + subprocess mgmt); **`codex-mcp`** = client-side *integration* layer (connection mgmt over `rmcp-client`). `execpolicy` (current) and `execpolicy-legacy` (deprecated) coexist.

### Finding 3: Entanglement is dominated by `codex-protocol`; a clean leaf set exists

**Evidence:** subagent hub_frequency — `codex-protocol`:12, `codex-utils-absolute-path`:8, `codex-login`:6, `codex-api`:5, `codex-exec-server`:5, `codex-config`:4, `codex-app-server-protocol`:4. Leaf candidates (0–1 internal deps): `codex-execpolicy` (1), `codex-execpolicy-legacy` (0), `codex-keyring-store` (0), `codex-process-hardening` (0).

**Detail:** Practical extraction boundary: crates whose internal deps are only `{utils-absolute-path, process-hardening, keyring-store, install-context, + a protocol slice}` are extractable with bounded effort. Crates pulling `{api, login, exec-server, config, core}` effectively drag the whole codex model/agent stack. `core-api` (80 LOC) is a facade over **13** internal deps incl `codex-core` — a tripwire, not a reuse target.

### Finding 4: Non-determinism concentrates in model-routing + daemon; sandbox/policy is pure or fs-bounded

**Evidence (path:line, CWD-relative to `codex/`):**
- Pure / replay-safe logic: `codex-model-provider` (delegates; 0 I/O hits), `codex-model-provider-info` (metadata only), `codex-mcp-server` (rmcp owns net), `codex-keyring-store`, `codex-process-hardening`.
- fs-only (load-then-eval-pure): `execpolicy/src/amend.rs:1,133,212` (Starlark rule load); `apply-patch/src/lib.rs:1307,1333`.
- net+clock concentrated: `codex-api/src/files.rs:7,8` + `sse/responses.rs:423` (HTTP/SSE); `app-server-daemon/src/lib.rs:449,453,702,704` (timeouts) + `client.rs:15,63` (sockets); `rmcp-client/src/oauth.rs:485,498,515` (token validation).
- rng (intrinsic to crypto): `secrets/src/local.rs:23,24` (age nonce).

**Detail:** Confirms the seam map — model HTTP transport (`codex-api`), daemon transport (`app-server-daemon`), and MCP OAuth (`rmcp-client`) own the net/clock and must sit behind IdeaPot D3 ports recording D2 frozen-utterance bundles. The **sandbox launchers and policy evaluators are deterministic in their decision logic** (I/O is the launched-process side effect, recorded as a capability-execution event under D5).

## Deduced Conclusions

### Deduction 1: Codex's reuse value for IdeaPot is concentrated in OS-sandbox + policy, not model/MCP

**Based on:** Findings 3 + 4.

**Reasoning:** The crates that are (a) hardest for IdeaPot to build from scratch (Landlock/seccomp/bwrap, Starlark allowlist) are also (b) the least coupled to `codex-core` and (c) deterministic in their decision logic. Conversely, the model-routing/MCP crates are either thin orchestration over the `codex-core` god-crate (high coupling → rebuild) or thin wrappers over external crates IdeaPot can adopt directly (`rmcp`, `reqwest`, `similar`, tree-sitter).

**Conclusion:** Target the **sandbox cluster** (`linux-sandbox`+`sandboxing`+`process-hardening`) and the **policy engine** (`execpolicy`) for extraction/vendoring; **rebuild** model-routing, MCP, and daemon-transport against IdeaPot's own D2 provenance bundle and D5 capability manifest, reading codex only as a reference.

### Deduction 2: IdeaPot's wire protocol divergence forces a daemon-transport rebuild

**Based on:** `app-server-daemon` couples to `codex-app-server-protocol` (codex's RPC schema); IdeaPot D5 mandates a *typed capability-id + structured-args against a server-known capability manifest*, versioned envelope, command-id idempotency.

**Reasoning:** The transport *mechanics* (tokio UnixListener + `tokio-tungstenite` WS) are reusable as a **pattern**, but the *schema* is fundamentally different — adopting codex's protocol crate would import the wrong contract.

**Conclusion:** Rebuild the daemon envelope; copy the UDS+WS plumbing pattern, not the crate.

## Reusability Matrix (the deliverable)

Grades: **Adopt-as-dep** (git/path dep, ~0 surgery) · **Vendor-and-wrap** (copy crate + cut bounded deps, wrap behind IdeaPot port) · **Extract** (pull crate + vendor its internal-dep slice into an IdeaPot crate) · **Rebuild** (reimplement; read codex as reference) · **Ignore/Skip**.

| Crate (pkg) | Layer | LOC | Internal deps | Det. | Grade | Rationale / IdeaPot mapping |
| --- | --- | ---: | ---: | --- | --- | --- |
| `codex-linux-sandbox` | sandbox | 6.7k | 5 | net+fs (intrinsic) | **Extract** ★ | Landlock+seccomp+bwrap — hardest-to-build, security-critical. Core of D5 sandbox. Deps bounded (sandboxing+process-hardening+protocol-slice). |
| `codex-sandboxing` | sandbox | 5.0k | 3 | clock+fs | **Extract** ★ | bwrap + proxy abstraction; extracts as a pair with linux-sandbox. |
| `codex-process-hardening` | sandbox | 0.2k | 0 | pure | **Adopt-as-dep** | Leaf, libc-only. Signal masking / rlimits / core-dump disable for the daemon. |
| `codex-execpolicy` | allowlist (D5) | 1.8k | 1 | fs-then-pure | **Vendor-and-wrap** ★ | Starlark prefix-rule engine = D5 "daemon holds the local allowlist". Pure eval. (Design import: adopts Starlark as policy language.) |
| `codex-keyring-store` | creds (D5) | 0.2k | 0 | pure | **Adopt-as-dep** | Per-device credential storage (D5 per-device credential). Trivial leaf. |
| `codex-model-provider-info` | model catalog (D2/FR-28) | 1.0k | 3 | pure | **Vendor-and-wrap** | Pure model-capability catalog → feeds intelligence-tiered routing + D2 model-id pinning. Cut the `codex-api` types dep. |
| `codex-secrets` | crypto (D14) | 0.7k | 2 | rng (age) | **Reference / Vendor-and-wrap** | `age` encryption + keyring. Partial fit to D14 per-subject crypto-shredding (codex stores general secrets, not per-subject keys). Strong `age` reference. |
| `codex-network-proxy` | egress (D5) | 11.3k | 3 | net+fs+clock | **Extract (strategic)** | Network-level egress allowlist/SOCKS5/cert mgmt via `rama` — enforces D5 outbound boundary at the wire. High value but heavy (rama framework). Decide vs app-level capability gating. |
| `codex-rmcp-client` | MCP client | 7.6k | 8 | net+clock | **Vendor-and-wrap OR Rebuild-on-`rmcp`** | Substantive (OAuth2 + stdio transport + subprocess mgmt) but 8 deps + pins a custom `reqwest 0.13`. Vendor only if OAuth MCP servers are a v1 need. |
| `codex-apply-patch` | file edits | 4.7k | 2 | fs (intrinsic) | **Rebuild on `similar`+tree-sitter** | Wrapper coupled to `exec-server`. IdeaPot's doc mutation is structured Change Proposals (D4), not file patches. Adopt the underlying crates directly if file-editing a capability. |
| `codex-model-provider` | routing | 1.8k | 11 | pure | **Rebuild (reference trait shape)** | Pure logic but 11 deps = whole codex model stack. IdeaPot routing (cheap/frontier by task type + D2 freeze) is bespoke. Borrow the `async-trait` provider abstraction shape. |
| `codex-api` | provider HTTP | 10.2k | 3 | net+fs | **Rebuild (reference SSE/WS)** | Doesn't capture IdeaPot's D2 bundle (provider_response_id/finish_reason/canonical_hash). Strong reference for SSE + tungstenite. Coupled to `codex-client`. |
| `codex-models-manager` | model cache | 2.0k | 7 | clock+fs | **Rebuild/Skip** | `Utc::now` cache invalidation = keep behind a port; caching policy is IdeaPot-specific. |
| `codex-mcp-server` | MCP server | 2.5k | 9 | pure(rmcp) | **Rebuild on `rmcp`** | 9 deps incl `codex-core`. Reference the server wiring; build on `rmcp` directly. |
| `codex-mcp` | MCP client integ | 6.1k | 11 | clock+fs | **Rebuild on `rmcp`** | 11 deps incl `model-provider`. Most entangled MCP crate. |
| `codex-app-server-daemon` | daemon transport | 3.0k | 4 | clock+net+fs | **Rebuild (reference UDS+WS pattern)** | Coupled to codex's RPC schema; IdeaPot needs its own capability envelope (Deduction 2). Copy the plumbing, not the crate. |
| `codex-shell-command` | shell parse | 6.4k | 2 | clock+fs | **Skip/Rebuild** | Parses/validates arbitrary bash — counter to D5 "no `bash $STRING` on the wire; typed capability-id only". Relevant only if a capability wraps a shell. |
| `codex-shell-escalation` | privilege esc | 2.2k | 2 | clock+net+fs | **Skip** | sudo/doas escalation — anti-goal for IdeaPot's self-hosted team-trust-boundary model; added attack surface. |
| `codex-execpolicy-legacy` | — | 1.8k | 0 | fs | **Ignore** | Deprecated; prefer `codex-execpolicy`. |
| `codex-core-api` | facade | 0.08k | 13 | pure | **Ignore** | 80-LOC facade over `codex-core` — a coupling tripwire. |

★ = highest-value, lowest-regret reuse targets.

## Hypothesized Paths

### Hypothesis 1: Candidate crates extractable with a bounded "core/protocol" tax

**Status:** Confirmed (partial)

**Resolution:** Confirmed for the **sandbox + policy + leaf** crates — their internal deps are a bounded set (`utils-absolute-path`, `process-hardening`, `protocol`-slice). **Refuted** for model-routing/MCP/daemon crates: they pull 7–13 internal deps spanning `api`/`login`/`exec-server`/`config`/`core`, which is the whole codex stack, not a bounded tax (Finding 3). The hub is `codex-protocol` (12×), broader than the predicted `core/protocol/config`.

### Hypothesis 2: Net/clock concentrates in model-routing + daemon, not policy/patch

**Status:** Confirmed

**Resolution:** Confirmed by Finding 4. `execpolicy` and `apply-patch` are fs-bounded with pure decision logic; net/clock cluster in `codex-api` (HTTP/SSE), `app-server-daemon` (sockets/timeouts), and `rmcp-client` (OAuth). These are the port seams.

## Missing Evidence

| Gap                                          | Impact                                              | How to Obtain                                       |
| -------------------------------------------- | --------------------------------------------------- | --------------------------------------------------- |
| Exact `codex-protocol` types used by sandbox cluster | Precise sizing of the recommended Extract effort | Outcome 4: grep sandbox crates for `codex_protocol::` imports |
| Test-suite portability of sandbox crates     | Whether codex's sandbox tests transfer              | Inspect `linux-sandbox/tests` + CI assumptions      |
| `rama` framework footprint (network-proxy)   | Cost of the strategic egress-proxy extract          | Inspect network-proxy `[dependencies]` rama surface |

## Source Code Trace

_Decision logic seams confirmed (Finding 4). Precise extraction-boundary trace deferred to optional Outcome 4 (Backlog #7)._

## Conclusion

**Confidence:** Medium-High. Confirmed: license, crate identities, internal-dep coupling graph, non-determinism seam map, and the resulting grades. Remaining uncertainty is *effort sizing* (the exact `codex-protocol` slice the sandbox cluster needs), not *direction*.

**Bottom line:** Reuse codex for what it's uniquely good at and IdeaPot is not — **OS sandboxing (`linux-sandbox`+`sandboxing`+`process-hardening`) and the Starlark allowlist (`execpolicy`)** — plus two trivial leaves (`keyring-store`, `process-hardening`). Treat the **model-routing, MCP, and daemon-transport** layers as **rebuild-with-reference**, because they're either welded to `codex-core` or are thin wrappers over external crates (`rmcp`, `reqwest`, `similar`) IdeaPot should depend on directly — and because IdeaPot's D2 provenance bundle and D5 capability manifest are contracts codex doesn't share. `secrets`/`network-proxy` are strategic options for D14/D5 to weigh in technical research.

## Recommended Next Steps

### Fix direction (reuse direction)
- **Extract** the sandbox cluster behind an IdeaPot `CapabilitySandbox` port; **vendor-and-wrap** `execpolicy` as the D5 allowlist evaluator; **adopt-as-dep** `process-hardening` + `keyring-store`.
- **Rebuild** model-routing/MCP/daemon-transport against D2/D5, depending directly on `rmcp`/`reqwest`/`similar`.
- Route the matrix into **`bmad-technical-research`** for an adoption plan (effort + sequencing + dependency-version reconciliation incl. the `reqwest 0.13` pin), then **`bmad-correct-course`** to fold chosen crates into architecture.md's tech section + affected epics.

### Diagnostic (optional Outcome 4)
- Trace the `codex-protocol` slice imported by `linux-sandbox`/`sandboxing` to size the Extract precisely (Backlog #7).

## Side Findings

- `codex-secrets` uses **`age`** for encryption — a strong, auditable reference for IdeaPot's D14 crypto-shredding (per-subject keys), though it stores general secrets rather than per-subject-keyed data.
- `codex-network-proxy` (11.3k LOC, `rama`) enforces egress at the network layer — a heavier but stronger alternative to app-level capability gating for D5's outbound boundary; worth an explicit ADR.
- `codex-execpolicy` adopting **Starlark** as the policy language is a notable design import — pulls a Starlark interpreter into the daemon; weigh vs a simpler typed-allowlist for IdeaPot's narrower D5 capability set.
- The `reqwest 0.13` custom pin in `rmcp-client` is a dependency-version reconciliation risk against IdeaPot's chosen HTTP stack.
