# Investigation: rustain ModelPort slice — disposition for IdeaPot adoption

## Hand-off Brief

1. **Disposition: VENDOR-AND-WRAP** the rustain `StreamingProvider` slice (~12 files) into IdeaPot `adapters/llm`, behind an IdeaPot-owned `ModelPort`. Adopt-as-path-dep is disqualified (single 157k-LOC alpha crate has no feature to select just the providers — it drags everything); rebuild-with-reference over-invests (the streaming parsers are the expensive part and they extract cleanly).
2. **The slice extracts cleanly** (only `normalize_base_url`, ~10 lines, must inline; `model_catalog_cache` stubbed) with **zero session/profile/approval/channel/reducer/agent-loop drag** — confirmed off the replay path, daemon-side behind ModelPort (D3/D11/D29 honored).
3. **D2-gap is small and bounded:** the *only* field that touches vendored wire code is `provider_response_id` (recoverable for Anthropic + OpenAI, honest-null for Ollama); every other D2 field is IdeaPot application-layer stamping you'd write regardless. Effort **M**, D2-gap design risk **Low–Medium**. Hand the AC deltas to bmad-correct-course.

## Case Info

| Field            | Value                                                                                  |
| ---------------- | -------------------------------------------------------------------------------------- |
| Ticket           | N/A (steered by technical-research §5/§6, 2026-06-22)                                   |
| Date opened      | 2026-06-22                                                                              |
| Status           | Concluded                                                                               |
| System           | rustain v0.1.2 (edition 2024, MSRV 1.91, ~157k LOC single crate, MIT) at `../rustain/` |
| Evidence sources | rustain source (direct reads + 4 delegated agents); IdeaPot architecture/epics/research |

## Problem Statement

The technical-research doc concluded rustain "needs-its-own-investigation WITH a strong steer": scope reuse to the **ModelPort provider slice** + a **D2-provenance delta**, not the whole crate. Decide ONE disposition for that slice and design the provenance delta any choice must add, honoring D3/D11/D29 (nothing reused on the replay path; ModelPort is a daemon-side adapter; the produced utterance is a frozen D2 fact replay re-reads, never re-calls).

## Reference: IdeaPot D2 frozen-utterance bundle (architecture.md:69)

> D2 pins: **model id/version**, **prompt** + **`prompt_template_version`**, **`tokenizer_id`**, **sampling params**, **`tool_call_results`**, **`provider_response_id`**, **`finish_reason`**, **retrieved-context content-hash**, the **exact output**, plus a bundle **`canonical_hash`**. Inputs are *provenance*, not a reproduction recipe. "This is what the model *said*, not what is *true*."

Binding: D3/D11 (no model call on replay path), D13/D29 byte-identical replay + **panic-adapter** (a network call on replay is structurally unrepresentable), D18 ModelPort thin-worker / daemon dial-out ("redacted bytes in → frozen utterance out"), D28 cost-as-facts, D41 McpClientPort seam, D42 generation-as-saga (replay re-reads `GenerationProduced`/`UtteranceRecorded`, never re-calls).

## Evidence Inventory

| Source                                                   | Status    | Notes                                                                                          |
| -------------------------------------------------------- | --------- | --------------------------------------------------------------------------------------------- |
| `domain/ports/provider.rs` (StreamingProvider)           | Available | Direct read. Trait :37; also exposes non-billable `connectivity_probe()` :69 (bonus for 4.3). |
| `domain/models/{stream,usage,completion,provider}.rs`    | Available | Direct read. Response-model field inventory confirmed (see Findings 1–3).                      |
| `adapters/{anthropic,openai,ollama}` wire handling       | Available | Agent 1 + direct spot-verify of openai/types.rs:216 and anthropic/types.rs:214.               |
| Extraction coupling / import closure                     | Available | Agent 2. Clean cut line; only `normalize_base_url` drags.                                      |
| `domain/errors.rs` (ProviderError)                       | Available | Direct read :104–133. Derives only `thiserror::Error`; zero internal deps.                     |
| architecture.md D2 bundle + D18/D28/D29/D42              | Available | Direct read :69 + decision lines.                                                              |
| epics.md ACs 5.1a/5.1c/5.4/4.3/4.6                       | Available | Agent 3, verbatim with line numbers.                                                           |
| `adapters/mcp` rmcp-1.0 client                           | Available | Agent 4 (brief, out-of-band).                                                                  |

---

## Confirmed Findings

### Finding 1: StreamChunk carries no model identity and no provider response id
**Evidence:** `domain/models/stream.rs:20`. Variants: Text/Thinking/ToolUse/ToolResult/Error/Blocked/`TurnComplete{stop_reason}`/`Usage{usage, session_id}`.
**Detail:** `model_id` is request-side only (`CompletionOptions.model`, `completion.rs:10`); never echoed on the response stream. There is **no `provider_response_id`** field anywhere in the response models. `finish_reason` is present as `StopReason` (`stream.rs:9`) on `TurnComplete`.

### Finding 2: CompletionOptions captures only `temperature` as a sampling param
**Evidence:** `domain/models/completion.rs:9` — model, max_tokens, system_prompt, **temperature**, tools. No top_p / top_k / seed / stop / penalties. (Confirms a real sampling-params delta if D2 needs more than temperature.)

### Finding 3: UsageInfo carries the input/output token split (D28-ready)
**Evidence:** `domain/models/usage.rs:10` — input_tokens, output_tokens, cache_creation_input_tokens, cache_read_input_tokens, reasoning_tokens. rustain ships a ledger (`TokenUsage` :30, `UsageLedgerEntry` :48) and `pricing.rs` as reference. **All 3 providers supply both input+output tokens** (Anthropic msg_start + msg_delta; OpenAI final chunk via hardcoded `stream_options.include_usage=true`; Ollama `prompt_eval_count`/`eval_count` on `done`). Emission **timing differs** — the wrapper must accumulate the terminal Usage chunk.

### Finding 4: provider_response_id recoverability is per-provider (the known gap)
**Evidence (direct verify):**
- **OpenAI (+ Gemini/OpenRouter/variants):** `OpenAiStreamEvent.id: Option<String>` (`adapters/openai/types.rs:216`) is **parsed-then-DROPPED** — annotated `#[allow(dead_code)]`. The `model` echo (`:222`) is likewise parsed-then-dropped. → **Recoverable** (already deserialized; just thread it; bonus: response-served model id also recoverable, useful for OpenRouter re-routing).
- **Anthropic:** `MessageStartPayload` (`adapters/anthropic/types.rs:214`) has **only `usage`** — the wire `message.id` (`msg_…`) is **never parsed**. → **Recoverable** with a small wire-struct add (`pub id: Option<String>`) + emit on message_start.
- **Ollama:** NDJSON `OllamaChatResponse` (`adapters/ollama/mod.rs:~547`) has no id field; the wire protocol carries none. → **Unrecoverable** → record `None` honestly (D8/D16: lose, never manufacture).

### Finding 5: finish_reason mapping is lossy (unknown → EndTurn)
**Evidence:** Anthropic `adapters/anthropic/stream.rs:151-160`, OpenAI `adapters/openai/stream.rs:120-154` ("length"→MaxTokens), Ollama `adapters/ollama/mod.rs:474-477` (only 2 arms; "stop"→EndTurn). Unknown wire reasons collapse to `EndTurn`. For D2 fidelity IdeaPot should **preserve the raw wire finish_reason string** alongside the collapsed enum (small adapter-side add).

### Finding 6: tool_call_results are fully captured
**Evidence:** `StreamChunk::ToolUse{id,name,input}` + `ToolResult{id,content,is_error}` (`stream.rs:29-38`); per-adapter the id+name+JSON input are fully captured (Anthropic `stream.rs:137-141`, OpenAI `stream.rs:134-138`, Ollama `mod.rs:460-466`, the last synthesizing an id if the wire omits it). D2 `tool_call_results` is satisfied by assembling these from the drained stream at the app layer.

### Finding 7: The slice has a clean cut line; zero orchestration drag
**Evidence (Agent 2 + direct):** `ProviderError` (`domain/errors.rs:104-133`) derives only `thiserror::Error`, zero internal imports. The only forced drag is `crate::infrastructure::utils::normalize_base_url()` (3 call sites: `anthropic/mod.rs:77`, `openai/mod.rs:77`, `ollama/mod.rs:47`; ~10 lines, inline). `model_catalog_cache` is optional (load/save only; stub). Value objects `message.rs`/`tools.rs`/`content.rs` are pure serde. `adapters/provider/{router,registry}.rs` are **optional** (bare adapters+trait compile without them). **No** session / profile / approval / channel / budget / reducer / event_loop / orchestration / conversation / turn coupling is pulled in.

### Finding 8: No tokio in the port signature → lands in IdeaPot application layer (Pattern 0 safe)
**Evidence (Agent 2):** `StreamingProvider` uses `async_trait` + `futures::stream::BoxStream` — runtime-agnostic at the trait boundary. `tokio::sync::Mutex` / `JoinHandle` appear only in **private adapter struct fields** (`anthropic/mod.rs:13-14`, `openai/mod.rs:25-26`, `ollama/mod.rs:19-20`), never in signatures. The adapters require a tokio runtime → they belong in IdeaPot's **application/adapter layer** (tokio allowed), **never** the pure `domain` (Pattern 0). Matches architecture wiring "`adapters/llm` (ModelPort)" (D42).

### Finding 9: connectivity_probe() is a built-in non-billable check (bonus for Story 4.3)
**Evidence:** `domain/ports/provider.rs:59-69` + `ProbeOutcome{latency}` :12. The trait already mandates a **non-billable** probe (`GET /v1/models` Anthropic/OpenAI, `GET /api/tags` Ollama) with `401/403→AuthenticationFailed`, transport→`Offline`, `404/405→EndpointUnsupported` (`errors.rs:128`). This directly fills Story 4.3 AC2's `HealthProbePort` non-billable requirement — built, by design, with the right FSM.

### Finding 10: A2A is README-claimed, code-absent (excluded)
**Evidence:** README:17/72/373/382/402-403 ("Planned (Epic 14)", "v1.5/v2.0 Planned"); `src/` has only `#[non_exhaustive]` placeholders + doc comments (`tool_call.rs:42`, `node_state.rs:6`, `capability_id.rs:23`, `capability_provider.rs:27/48`) and literal `"a2a n/a"` in `tui/version_info.rs:12`. No A2A adapter, no transport. Roadmap-only → excluded from the slice.

---

## Deduced Conclusions

### Deduction 1: Disposition = VENDOR-AND-WRAP
**Based on:** Findings 4, 7, 8 + crate facts (157k-LOC single crate, v0.1.2 alpha, MIT, user-owned).
**Reasoning:**
- **adopt-as-path-dep is disqualified.** rustain is one crate with no Cargo feature isolating the providers; a path/git dep pulls **all 157k LOC** (session/approval/channel/tui/scheduler/mcp) into IdeaPot's dependency tree and attack surface — antithetical to a credential-less thin daemon worker (D18) and to the determinism discipline. It is also **alpha** (v0.1.2); binding IdeaPot's D2 canonical bytes to an evolving alpha's serde shapes is a liability. And the D2 delta requires editing wire structs (Finding 4) — clean only if IdeaPot owns the code.
- **rebuild-with-reference over-invests.** The genuinely expensive parts — Anthropic's `message_start`/`content_block_delta`/`message_delta` SSE state machine, OpenAI chunk accumulation, Ollama NDJSON, usage/finish mapping — extract cleanly (Finding 7). Re-deriving them is **L** effort for no provenance benefit a vendored copy can't also get.
- **vendor-and-wrap wins.** Copy ~12 files, inline one function, stub one cache, add the bounded D2 delta *in code you own*, wrap behind IdeaPot `ModelPort`. MIT + user authorship make it frictionless. Effort **M**.
**Conclusion:** Vendor the slice; wrap behind an IdeaPot-owned ModelPort; keep all vendored types adapter-internal.

### Deduction 2: The D2 canonical bytes must NOT be rustain's StreamChunk (the critical guardrail)
**Based on:** Finding 8 + D13 (canonical codec + golden vectors) + alpha status.
**Reasoning:** If IdeaPot canonical-hashes rustain's `StreamChunk`/`UsageInfo` directly, rustain's `#[serde(rename_all="camelCase")]` choices and alpha churn would define IdeaPot's golden vectors — fragile and a layering violation.
**Conclusion:** Define an **IdeaPot-owned D2 bundle value object** in `domain`; the `adapters/llm` wrapper drains the vendored stream and *assembles* that bundle; canonical-hash the IdeaPot type. Vendored types never cross into `domain`/ledger.

### Deduction 3: The slice sits daemon-side, off the replay path (D3/D11/D29 honored)
**Based on:** Findings 7 + 8 + epics 5.1c AC2 + architecture D29/D42.
**Reasoning:** `stream_completion(messages, options)` reads no session/ledger/reducer state (Finding 7) → it is a pure dial-out: redacted envelope in → token stream out (D18). It is invoked only by the D34 saga shell (`LlmCallRequested → ModelPort → LlmCallReturned`); replay re-reads the recorded `UtteranceRecorded`/`GenerationProduced` fact and never re-enters the adapter — the D29 panic-adapter makes a network call on the replay path structurally unrepresentable.
**Conclusion:** Confirmed — the vendored slice never touches the reducer/replay path.

---

## The D2-Provenance Delta (the deliverable)

Two buckets. **Only Bucket A touches vendored wire code.**

### Bucket A — adapter wire-response deltas (edit the vendored adapters)
| D2 field | Source | Action | Effort |
| --- | --- | --- | --- |
| `provider_response_id` (Anthropic) | wire `message.id` on `message_start`, **never parsed** (types.rs:214) | add `pub id: Option<String>` to `MessageStartPayload`; emit via stream (e.g. a new `StreamChunk::ResponseMeta{id, model}` or carry on `Usage`) | S |
| `provider_response_id` (OpenAI/variants) | wire `id`, **parsed-then-dropped** (types.rs:216, `#[allow(dead_code)]`) | un-drop; thread to the emitted meta. Also un-drop `model` echo (:222) | S |
| `provider_response_id` (Ollama) | none in NDJSON | record **`None`** (honest-null, D8/D16) — do **not** synthesize | S |
| `finish_reason` (raw) | lossy enum collapse (Findings 5) | preserve the raw wire string alongside `StopReason` before the match | S |
| `sampling params` beyond temperature | `CompletionOptions` has only `temperature` (Finding 2); Ollama sends none | **Recommend: record only what was actually sent (temperature, max_tokens) — honest.** If D2 schema *mandates* top_p/seed: extend `CompletionOptions` + 3 request structs | S (honest) / **M** (full expansion — the dominant risk knob) |

### Bucket B — IdeaPot application-layer stamping (no rustain dependency; you'd build these anyway)
| D2 field | Where it comes from |
| --- | --- |
| `model id/version` | echo of the request (`CompletionOptions.model`) — confirm against OpenAI's now-recoverable served-model echo |
| `prompt` + `prompt_template_version` | IdeaPot owns the template/envelope → stamp at the saga before ModelPort |
| `tokenizer_id` | app-layer map keyed by model id |
| `tool_call_results` | assemble from drained `ToolUse`/`ToolResult` chunks (Finding 6) |
| `retrieved-context content-hash` | IdeaPot context-assembly (D37/context_bundle) — hash before freeze; **rustain has no notion of this** |
| `exact output` | accumulate `Text` chunks from the stream |
| `canonical_hash` (bundle) | IdeaPot `domain` canonical codec (D13) over the IdeaPot-owned D2 bundle (Deduction 2) |
| cost fact (D28) | tokens (Finding 3) × price (rust_decimal, 0006_cost.sql / 5.4 AC2) |

**D2-gap design risk: Low–Medium.** Low because only `provider_response_id` genuinely touches wire code and it's recoverable for 2 of 3 providers (honest-null for the 3rd). The Medium component is exactly one knob: whether IdeaPot's frozen D2 schema *requires* sampling params beyond temperature — if so, per-adapter request expansion is an extra **M**. Mitigate the structural risk with Deduction 2 (IdeaPot-owned D2 type defines canonical bytes, not rustain's).

---

## Cut Line (concrete)

**VENDOR (into IdeaPot `adapters/llm/`, ~12 files):**
- `domain/ports/provider.rs` (StreamingProvider + ProbeOutcome) — re-home as the adapter-internal provider trait behind ModelPort
- `domain/models/{stream,usage,completion,provider,message,tools,tool_call,content}.rs` (+ `provider_capabilities.rs`, `pricing.rs` optional)
- the `ProviderError` enum from `domain/errors.rs:104-133`
- `adapters/anthropic/{mod,types,sse,stream}.rs`
- `adapters/openai/{mod,types,variant,stream,discovery,allowlists}.rs`
- `adapters/ollama/mod.rs`

**INLINE / STUB:** `infrastructure::utils::normalize_base_url` (~10 lines, inline); `model_catalog_cache` (stub — IdeaPot has its own catalog).

**SKIP (do not vendor):** `adapters/provider/{router,registry}.rs` + `domain/models/router.rs` — IdeaPot has its own D28/Story-5.4 routing; rustain's `ModelDescriptor.pricing_tier` is a reference only. Everything else in the crate is out.

**Deps pulled (all align with IdeaPot per research doc):** tokio 1.x, reqwest 0.12 (rustls), futures, async-trait, serde/serde_json, thiserror, tracing + the SSE parsing used by `anthropic/sse.rs`. No git deps, no `[patch]`.

---

## Story AC deltas (hand-off to bmad-correct-course)

> Note: epics.md mentions neither `StreamingProvider` nor `provider_response_id` (Agent 3 grep) — these deltas *add* the provenance contract, they don't contradict existing wording.

- **Story 5.1a (ModelPort & redaction canary; epics.md:956-962).** AC1's "redacted envelope in → **frozen machine-asserted utterance** out (D2)" must specify that the frozen utterance is an **IdeaPot-owned D2 bundle assembled from a vendored rustain provider stream**, carrying `provider_response_id` where available and **honest-null for Ollama** (Deduction 2 + Bucket A). Redaction stays an IdeaPot app-layer pure transform *before* the call — canary unaffected.
- **Story 5.1c (LLM-call saga / replay-as-fact; epics.md:980-990).** AC2's "stream-native cassette (token deltas)" maps **directly** onto the vendored `BoxStream<StreamChunk>` — note the cassette records the drained StreamChunk deltas **plus** the assembled D2 bundle incl. `provider_response_id`. The "replay re-reads, never re-calls / panic-adapter" contract is preserved (Deduction 3). Add: the recorded utterance includes the provenance bundle.
- **Story 5.4 (routing & cost-as-facts; epics.md:1028-1038).** AC2 holds — add the **source-of-tokens** note: the cost fact's token split comes from the vendored `UsageInfo` (present for all 3 providers; accumulate the terminal Usage chunk per Finding 3); rustain `pricing.rs` is a reference for the price side.
- **Story 4.3 (provider config & non-billable probe; epics.md:868-882).** **Positive delta — gets easier.** AC2's `HealthProbePort` non-billable check is **already implemented** as `connectivity_probe()` (Finding 9) with the matching ✓/✗/○ FSM; reuse the vendored probe as the adapter. AC1 tier assignment stays IdeaPot config (`ModelDescriptor.pricing_tier` as reference).
- **Story 4.6 (MCP/skills seam; epics.md:928-942) — out of band.** No ModelPort-slice AC change. Note only that rustain's rmcp-1.0 client is an available reference for the deferred D41 seam (below).

---

## Side Findings

- **MCP (D41, out-of-band; Agent 4).** rustain uses **official rmcp 1.0** (`Cargo.toml:563`, features `client` + `transport-child-process`, optional behind an `mcp` flag). No dedicated `McpClientPort` — the client (`adapters/mcp/client.rs`) is wrapped by a `CapabilityProvider` trait and is **separable** (spec pre-resolved; no profile/workspace config loading inside the client), but coupled to rustain's `AppEvent` + domain models and **stdio-only** (HTTP/SSE deferred). **Verdict:** a cleaner, idiomatic rmcp-1.0 reference for the deferred D41 seam than a cross-runtime codex client — usable as a reference with ~2–3h of event/model decoupling. Reference only; invocation stays deferred per Story 4.6.
- **Bonus recoverables:** OpenAI also parses-then-drops the response-served `model` (types.rs:222) — un-dropping it lets IdeaPot record the *actual* served model (matters for OpenRouter/Gemini routing where served ≠ requested).
- **Usage-emission timing** differs across providers (Anthropic incremental, OpenAI/Ollama terminal-only) — the wrapper must coalesce to a single final Usage before stamping the cost fact.

## Conclusion

**Confidence: High.** Disposition **vendor-and-wrap** is Confirmed-evidence-backed: the slice extracts with a clean cut line and zero orchestration drag (Findings 7-8, direct-verified), the D2 delta is bounded to `provider_response_id` threading in two adapters + honest-null in the third + raw-finish-reason preservation (Findings 4-5, direct-verified), cost-as-facts is ready (Finding 3), and a non-billable probe ships free (Finding 9). The slice provably sits daemon-side off the replay path (Deduction 3). The one open design choice — record-as-sent vs. mandate full sampling params — is the only Medium-risk knob; everything else is S/app-layer. The governing guardrail is Deduction 2: IdeaPot owns the D2 bundle type and its canonical bytes; vendored rustain types stay adapter-internal.

## Recommended Next Steps

1. **bmad-correct-course** (highest value) — apply the five Story AC deltas above (5.1a/5.1c/5.4/4.3, + 4.6 note) so the provenance contract and the vendor-and-wrap cut line are reflected in the epics before any story is built.
2. **Decision to pin:** confirm whether IdeaPot's frozen D2 schema records sampling params *as-sent* (temperature + max_tokens — recommended, S) or *mandates* top_p/seed (extra M across 3 adapters). This resolves the only Medium-risk knob.
3. **bmad-create-story** for the vendor-and-wrap mechanic once ACs are corrected (copy ~12 files, inline `normalize_base_url`, stub `model_catalog_cache`, add Bucket-A deltas, IdeaPot D2 bundle assembler).
