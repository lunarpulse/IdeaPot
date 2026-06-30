---
baseline_commit: 191d371
---

# Story 1.5a: Wire envelope & forward-reserved event fields
Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As a platform engineer,
I want the versioned wire envelope with reserved provenance/cost/source-capability fields,
So that the cross-tier contract is stable and Epics 10/11 are features, not schema migrations.

> **Seventh implementation story of Epic 1 — the wire/identity seam story.** Stories 1.1a/1.1b stood up the workspace, lints, layering guards, and the fail-closed gate registry. Story 1.2 built the canonical codec, golden vectors, and per-stream hash-chain (including `Actor{kind,id}` in `kernel/hashchain`). Story 1.3a built the pure `decide`/`evolve` Decider, the ledger ports, the application command handler (with SSI retry), and the Postgres adapter. Story 1.3b completed the determinism substrate with ClockPort/RngPort/IdPort, the clock-freeze primitive, and the replay panic-adapter. Story 1.4 built disposable projections, the drop→rebuild gate, and the `CommentThreadSummary` fold. **1.5a now defines the versioned wire envelope**, SSE frame types (types only — no transport), forward-reserved "capture-early, enforce-late" fields (provenance/causation, cost, source-capability), the `IdentityPort` seam with a dev-stub principal, and replaces the throwaway `CommentWire`/`EnvelopeKind` with the real wire DTOs. _[Source: epics.md#Story-1.5a lines 445–459; architecture.md D5/D25/D26/D45 transport; AR-7 wire envelope.]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — these are the contract. AC numbers added for traceability.)_

**AC1 — Wire crate dependency discipline and versioned envelope**
**Given** the `wire` crate (deps: `kernel` only — adapter-free, domain-free)
**When** the versioned envelope `{schema_version, command_id, kind, payload}`, the `XxxWire` DTOs, and the SSE tagged union (`DurableFrame{event_id:seq}` vs `EphemeralFrame{...}`, types only) are defined
**Then** the `web` crate built for `wasm32` links `wire` but neither `adapters` nor `application`.

**AC2 — Forward-reserved "capture-early, enforce-late" fields**
**Given** the "capture-early, enforce-late" reserved fields
**When** an event is written
**Then** the wire envelope carries (initially empty) **provenance/causation**, **cost**, and **source-capability** fields whose _defined_ fields round-trip losslessly, so the later DAG (E10) and cost/source-set (E11) read recorded data rather than migrating it.

> **AC2 scope clarification (preflight consensus, 2026-06-30):** "Round-trip losslessly" applies to the explicitly defined reserved fields (`cause_event_ids`, `originator`, `model_id`, `token_count`, `source_ref`), not to arbitrary unknown keys from future producers. Forward compatibility is achieved via additive `#[serde(default)]` fields — new fields are added to the structs in later epics; older binaries silently ignore unknown fields (the serde default). This is sufficient because E1 is a single-process system with no rolling-deploy scenario; if E10/E11 need mixed-version round-tripping, they can add their own forward-compatibility mechanism when the deployment topology is known. _[Preflight panel: Winston, Amelia, Murat, John — unanimous.]_

_[Source for AC1–AC2: epics.md#Story-1.5a lines 451–459.]_

> ⚠️ **Scope reconciliation — read before any task.**
> 1. **This story replaces the throwaway `CommentWire`/`EnvelopeKind` from 1.1a.** The current `wire/src/lib.rs` has a placeholder `CommentWire { body: String }` and `EnvelopeKind::Comment(CommentWire)`. These are replaced by the real versioned envelope and DTO types. Remove the throwaway types completely — they served only the 1.1a tracer smoke path (which has not been used since 1.2; the tracer is obsolete).
> 2. **The `IdentityPort` seam + dev-stub principal stay in E1 (1.5a).** The epics explicitly call this out: "Exception: the `IdentityPort` seam + dev-stub principal + `Actor{kind,id}` model stay here in E1, since Story 3.4 consumes the principal before E4's OIDC adapter exists." The `Actor{kind,id}` model already exists in `kernel/hashchain.rs` (from 1.2). This story adds the `IdentityPort` trait in `application/ports/` and a dev-stub adapter in `adapters/` (or testkit).
> 3. **The SSE tagged union is TYPES ONLY.** No actual SSE transport, no HTTP endpoints, no `EventSource`, no streaming. Just the type definitions `DurableFrame` and `EphemeralFrame` in the `wire` crate that later stories (3.1) will use for the actual SSE endpoint.
> 4. **Reserved fields are initially empty, no catch-all `extra` map.** The `provenance_causation`, `cost`, and `source_capability` fields on the wire envelope default to `None`/empty. Their defined fields round-trip through serialization losslessly. Forward compatibility uses additive `#[serde(default)]` fields — **NO `#[serde(flatten)]` or `extra: Map<String, Value>`** (preflight consensus: flatten causes `Value: !Eq` compile failure, rolling-deploy field-promotion hazard, perf cost, and `deny_unknown_fields` incompatibility). The actual producers are later epics (E5/E10/E11).
> 5. **No changes to the canonical codec or golden vectors.** The wire envelope is a JSON/serde boundary. The canonical codec (kernel) hashes the `EventHeader.payload` (which is the canonical bytes of the domain event). The wire envelope is a SEPARATE concern — it's the over-the-wire representation of commands and events. Wire DTOs use `serde`, not the canonical codec.
> 6. **No changes to the domain crate.** Domain is pure and unaware of wire DTOs. The `DomainEvent` enum stays as-is.
> 7. **No changes to the ledger ports or command handler.** The command handler still works with `RecordedDomainEvent` and `CommandInput`. Wire→domain translation is a server-layer concern that lands with the composition root (1.7a+).
> 8. **`serde` + `serde_json` are needed in `wire`.** The `wire` crate uses serde for JSON serialization of DTOs (this is the WIRE format, distinct from the canonical codec). `serde_json` is banned in `domain` by Pattern-0, but `wire` is explicitly the serde boundary.
> 9. **The `web` crate depends on `wire` (already true).** The Guard B wasm-clean check already passes because `web` links only `kernel` + `wire`. This story adds types to `wire` but no adapter/application dependencies.
> 10. **Update callers of `CommentWire`/`EnvelopeKind`.** The `application/src/lib.rs` currently imports `ideapot_wire::CommentWire`. The adapter `crates/adapters/src/comment_reference_stub.rs` and integration tests use these types. All callsites must be updated or removed.

## Tasks / Subtasks

- [x] **Task 1 — Define the versioned wire envelope (AC1, AC2)**
  - [x] Rewrite `crates/wire/src/lib.rs` (replace throwaway types). Define the wire envelope:
    ```rust
    /// Current wire envelope schema version.
    pub const WIRE_SCHEMA_VERSION: u32 = 1;

    /// Versioned wire envelope for all command/event payloads crossing crate boundaries.
    ///
    /// The envelope is the over-the-wire representation, serialized with serde_json.
    /// It is DISTINCT from the canonical codec (kernel) — the canonical codec hashes
    /// EventHeader.payload; this envelope wraps the full event/command for transport.
    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
    pub struct WireEnvelope<T> {
        pub schema_version: u32,
        #[serde(default)]
        pub command_id: Option<Uuid>,
        pub kind: String,
        pub payload: T,
        /// Forward-reserved: causal chain + provenance metadata.
        /// Initially None. E5/E10 populate with causation event IDs, originating
        /// comment/member references, and DAG node links.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub provenance_causation: Option<ProvenanceCausation>,
        /// Forward-reserved: cost attribution metadata.
        /// Initially None. E5/E11 populate with token counts, model IDs, prices.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub cost: Option<CostAttribution>,
        /// Forward-reserved: source capability + ACL metadata.
        /// Initially None. E3/E11 populate with source refs and capability flags.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub source_capability: Option<SourceCapability>,
    }
    ```
  - [x] Define the three reserved field types as additive structs (NO `#[serde(flatten)]`, NO `extra` map):
    ```rust
    /// Forward-reserved provenance/causation fields.
    /// Fields are additive-only after 1.5a. New fields use #[serde(default)].
    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
    pub struct ProvenanceCausation {
        /// IDs of causal predecessor events (DAG edges).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub cause_event_ids: Vec<u64>,
        /// Originating actor (comment author, agent, etc.).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub originator: Option<ActorWire>,
    }

    /// Forward-reserved cost attribution fields.
    /// Fields are additive-only after 1.5a. New fields use #[serde(default)].
    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
    pub struct CostAttribution {
        /// LLM model identifier used for this event/command.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub model_id: Option<String>,
        /// Token count (input + output) for this invocation.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub token_count: Option<u64>,
    }

    /// Forward-reserved source capability fields.
    /// Fields are additive-only after 1.5a. New fields use #[serde(default)].
    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
    pub struct SourceCapability {
        /// Source reference (URL, git ref, file path) for access inheritance.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub source_ref: Option<String>,
    }
    ```
  - [x] Add `serde` and `serde_json` to `crates/wire/Cargo.toml` dependencies (`serde_derive` is NOT needed — `serde = { features = ["derive"] }` re-exports the derive macros). `uuid` must have the `serde` feature enabled.

- [x] **Task 2 — Define wire DTOs (`XxxWire` types) (AC1)**
  - [x] Define concrete wire DTOs in `crates/wire/src/lib.rs` (or a separate `dtos.rs` module if the file grows large):
    ```rust
    /// Wire DTO for a comment event payload.
    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
    pub struct CommentAddedWire {
        pub comment_id: u64,
        pub author_id: String,
        pub body: String,
        /// Decimal as string on the wire (no float — architecture D11).
        pub reputation_score: String,
        pub parent_id: Option<u64>,
        /// Visibility tag as a typed enum; wire values are PascalCase.
        pub visibility: CommentVisibilityWire,
    }

    /// Wire DTO for an actor (identity attribution).
    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
    pub struct ActorWire {
        /// Actor kind as a typed enum; wire values are PascalCase ("Human", ...).
        pub kind: ActorKindWire,
        pub id: String,
    }

    /// Wire DTO for a recorded event (the full over-the-wire event representation).
    ///
    /// `payload` is `serde_json::Value` because the wire layer is format-agnostic
    /// over payload types. `Value` does NOT implement `Eq` (f64 NaN), so this type
    /// derives `PartialEq` only.
    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
    pub struct RecordedEventWire {
        pub event_id: u64,
        pub stream_id: Uuid,
        pub schema_version: u32,
        pub actor: ActorWire,
        pub recorded_at: i64,
        pub kind: String,
        pub payload: serde_json::Value,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub provenance_causation: Option<ProvenanceCausation>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub cost: Option<CostAttribution>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub source_capability: Option<SourceCapability>,
    }

    /// Wire DTO for a command submission payload.
    ///
    /// `command_id` lives on [`WireEnvelope`], not here — single ownership
    /// prevents disagreement between envelope and payload (preflight consensus).
    ///
    /// `payload` is `serde_json::Value` — derives `PartialEq` only (no `Eq`).
    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
    pub struct CommandWire {
        pub schema_version: u32,
        pub kind: String,
        pub payload: serde_json::Value,
    }

    /// Actor kind on the wire.
    ///
    /// Wire values are PascalCase to match the existing `kernel::hashchain::ActorKind`
    /// serialization. Unknown variants are rejected at deserialization time.
    #[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
    #[serde(rename_all = "PascalCase")]
    pub enum ActorKindWire {
        Human,
        Agent,
        System,
    }

    /// Comment visibility on the wire.
    ///
    /// Wire values are PascalCase ("Public", "Internal", ...).
    #[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
    #[serde(rename_all = "PascalCase")]
    pub enum CommentVisibilityWire {
        Public,
        Internal,
        Private,
    }

    /// Presence state on the wire.
    ///
    /// Wire values are snake_case ("viewing", "active", "ai_generating", ...).
    #[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
    #[serde(rename_all = "snake_case")]
    pub enum PresenceStateWire {
        Viewing,
        Active,
        AiGenerating,
        Away,
        StaleGone,
    }
    ```
  - [x] Pattern-6 naming: wire DTOs use `NounWire` suffix (CONVENTIONS.md).

- [x] **Task 3 — Define the SSE tagged union (types only) (AC1)**
  - [x] Define the SSE frame types in `crates/wire/src/lib.rs` (or `sse.rs` module):
    ```rust
    /// SSE tagged union — types only, no transport.
    ///
    /// Architecture D45/AR-7: the wire SSE envelope is a tagged union.
    /// `DurableFrame` sets the SSE `id:` line for `Last-Event-ID` resume.
    /// `EphemeralFrame` has no `id:` — presence/generation tokens are not resumable.
    ///
    /// The actual SSE endpoint lands in Story 3.1. This story defines only the types.
    /// Tag values are pinned with `#[serde(rename)]` to decouple the wire
    /// contract from Rust variant names. Renaming a variant without updating
    /// the rename attribute is a compile-time no-op but a wire-breaking change
    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
    #[serde(tag = "frame_type")]
    pub enum SseFrame {
        /// Durable event frame — sets SSE `id:` for Last-Event-ID resume.
        #[serde(rename = "durable")]
        Durable(DurableFrame),
        /// Ephemeral frame — no SSE `id:`, not resumable.
        #[serde(rename = "ephemeral")]
        Ephemeral(EphemeralFrame),
    }

    /// A durable event delivered over SSE. Sets `id: {event_id}` on the SSE stream.
    ///
    /// `event_id` here is the SSE reconnect cursor (authoritative for `Last-Event-ID`).
    /// `event.event_id` inside `RecordedEventWire` is the domain-level event identity.
    /// They carry the same value but serve different layers — the outer is transport,
    /// the inner is domain. Both are kept to avoid coupling the SSE layer to the
    /// event store's identity scheme.
    ///
    /// `DurableFrame` derives `PartialEq` only because it carries a `RecordedEventWire`,
    /// whose `serde_json::Value` payload is `!Eq`.
    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
    pub struct DurableFrame {
        /// SSE reconnect cursor — used as SSE `id:` for `Last-Event-ID` resume.
        pub event_id: u64,
        /// The full recorded event in wire format.
        pub event: RecordedEventWire,
    }

    /// An ephemeral frame delivered over SSE. No `id:` — not resumable.
    /// Presence, generation tokens, conflict notices.
    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
    #[serde(tag = "ephemeral_kind")]
    pub enum EphemeralFrame {
        /// Real-time presence update (viewing, active, away, etc.).
        #[serde(rename = "presence")]
        Presence(PresenceWire),
        /// Streaming generation token (AI output in progress).
        #[serde(rename = "generation_token")]
        GenerationToken(GenerationTokenWire),
        /// Real-time conflict notice (optimistic concurrency clash).
        #[serde(rename = "conflict_notice")]
        ConflictNotice(ConflictNoticeWire),
    }

    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
    pub struct PresenceWire {
        pub actor: ActorWire,
        /// Presence state as a typed enum; wire values are snake_case.
        pub state: PresenceStateWire,
        /// Optional region/context identifier. Omitted from JSON when `None`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub region_id: Option<String>,
    }

    /// Wire DTO for a streaming generation token.
    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
    pub struct GenerationTokenWire {
        pub token: String,
        pub generation_id: String,
    }

    /// Wire DTO for an optimistic concurrency conflict notice.
    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
    pub struct ConflictNoticeWire {
        pub block_id: String,
        pub expected_version: u64,
        pub actual_version: u64,
    }
    ```

- [x] **Task 4 — Define `IdentityPort` seam + dev-stub principal (AC1, epic cross-story rule)**
  - [x] Create `crates/application/src/ports/identity.rs`. Define:
    ```rust
    use async_trait::async_trait;

    /// Port for resolving the current principal (authenticated actor).
    ///
    /// Seam reserved in E1 (1.5a); dev-stub returns a fixed principal.
    /// Real OIDC adapter swaps in at E4 (Story 4.1).
    /// Story 3.4 consumes this port for source-inherited access boundaries.
    ///
    /// Made async from the start so that future OIDC/token-refresh checks do not
    /// force a breaking change on every consumer.
    #[async_trait]
    pub trait IdentityPort: Send + Sync {
        /// Resolve the current principal from the request context.
        /// Returns None if unauthenticated (the port never fabricates an identity).
        async fn current_principal(&self) -> Option<Principal>;
    }

    /// Authenticated principal — the actor behind the current request.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Principal {
        pub actor: Actor,
    }
    ```
  - [x] Add `pub mod identity;` to `crates/application/src/ports/mod.rs`.
  - [x] Re-export `IdentityPort` and `Principal` from `crates/application/src/lib.rs`.
  - [x] Create dev-stub in testkit: `crates/application/src/testkit/identity_stub.rs`:
    ```rust
    /// Dev-stub IdentityPort that returns a fixed human principal, or `None` in
    /// unauthenticated mode. Used in tests and the dev composition root until
    /// OIDC lands (E4).
    pub struct DevStubIdentity {
        pub principal: Option<Principal>,
    }

    impl DevStubIdentity {
        /// Authenticated dev-stub principal.
        pub fn new(actor_id: &str) -> Self {
            Self {
                principal: Some(Principal {
                    actor: Actor {
                        kind: ActorKind::Human,
                        id: actor_id.to_owned(),
                    },
                }),
            }
        }

        /// Unauthenticated dev-stub principal — exercises the `None` branch.
        pub fn unauthenticated() -> Self {
            Self { principal: None }
        }
    }

    #[async_trait]
    impl IdentityPort for DevStubIdentity {
        async fn current_principal(&self) -> Option<Principal> {
            self.principal.clone()
        }
    }
    ```

- [x] **Task 5 — Wire serialization tests (~12 tests in `wire/tests/`) (AC1, AC2)**
  - [x] Create `crates/wire/tests/envelope_round_trip.rs`. **Round-trip happy-path tests:**
    - `envelope_round_trip_with_all_reserved_fields` — construct a `WireEnvelope<CommentAddedWire>` with all three reserved fields populated, serialize to JSON, deserialize back, assert equality (`Eq` — no `Value` in structs now).
    - `envelope_round_trip_with_no_reserved_fields` — construct with all reserved fields `None`, serialize, deserialize, assert equality. Assert the JSON does NOT contain `provenance_causation`/`cost`/`source_capability` keys (`skip_serializing_if`).
    - `sse_frame_durable_round_trip` — serialize a `SseFrame::Durable(...)`, deserialize, assert equality.
    - `sse_frame_ephemeral_all_variants` — serialize each `EphemeralFrame` variant (`Presence`, `GenerationToken`, `ConflictNotice`), deserialize, assert equality.
    - `recorded_event_wire_round_trip` — `RecordedEventWire` with reserved fields populated, round-trip.
    - `command_wire_round_trip` — serialize a `CommandWire` (no `command_id` — lives on envelope), deserialize, assert equality.
  - [x] **Negative deserialization tests** (same file or `crates/wire/tests/envelope_negative.rs`):
    - `malformed_json_returns_error` — truncated/invalid JSON input to `serde_json::from_str::<WireEnvelope<CommentAddedWire>>()` returns `Err`, not panic.
    - `missing_required_field_returns_error` — JSON missing `schema_version` or `kind` fails cleanly.
    - `wrong_field_type_returns_error` — e.g., `"event_id": "not_a_number"` in `RecordedEventWire`.
    - `unknown_sse_discriminant_returns_error` — `"frame_type": "future_thing"` returns `Err` (documents forward-compat posture: unknown frame types are rejected, not silently accepted).
  - [x] **SSE tag pinning tests** (same file or `crates/wire/tests/sse_tags.rs`):
    - `sse_frame_tag_values_pinned` — serialize `SseFrame::Durable(...)` and `SseFrame::Ephemeral(...)`, assert JSON contains `"frame_type":"durable"` / `"frame_type":"ephemeral"` respectively (not Rust variant names).
    - `ephemeral_frame_tag_values_pinned` — serialize each `EphemeralFrame` variant, assert `"ephemeral_kind":"presence"` / `"generation_token"` / `"conflict_notice"`.
  - [x] **Forward-compatibility test:**
    - `unknown_fields_silently_ignored` — deserialize JSON with extra unknown keys into `ProvenanceCausation` (or `WireEnvelope`). Must succeed with unknown keys dropped (proves `deny_unknown_fields` is NOT set). This replaces the old `extra` map tests.
  - [x] **Golden vector snapshots** (`crates/wire/tests/golden/` directory):
    - `golden_wire_envelope` — serialize a fully-populated `WireEnvelope<CommentAddedWire>`, assert byte-exact match against a checked-in `.json` file. Catches accidental field renames, reordering, or `serde(rename)` drift.
    - `golden_durable_frame` — same for `SseFrame::Durable(...)`.

- [x] **Task 5b — IdentityPort tests (2 tests in `application/tests/`) (epic cross-story rule)**
  - [x] Create `crates/application/tests/identity_port.rs` (NOT in `wire/tests/` — `wire` cannot import `application`):
    - `dev_stub_returns_fixed_principal` — construct `DevStubIdentity`, call `current_principal()`, assert actor matches.
    - `principal_uses_existing_kernel_actor` — prove `Principal.actor` is the same `Actor` type from `kernel::hashchain` (structural assertion, not just name).

- [x] **Task 6 — Update callers of removed throwaway types**
  - [x] Remove `CommentWire` and `EnvelopeKind` from `crates/wire/src/lib.rs`.
  - [x] Update `crates/application/src/lib.rs`: remove `use ideapot_wire::CommentWire;` and the `CommentReferenceService` that used it (or update to use the new DTO). The `CommentReferenceService` is a 1.2-era layering tracer — evaluate whether it should be replaced or removed. If the `crates/adapters/src/comment_reference_stub.rs` adapter depends on it, update or remove that too.
  - [x] Update `crates/adapters/src/comment_reference_stub.rs` — this adapter uses `CommentWire`. Replace with the new `CommentAddedWire` or remove entirely if the smoke path is obsolete.
  - [x] Remove `crates/application/tests/comment_reference_integration.rs` — 1.1a-era tracer test superseded by the real `AddComment` command handler (1.3a). (`ping_integration.rs` already removed in a prior story — no action needed.)
  - [x] Ensure `cargo test --workspace` passes after all updates.
  - [x] Ensure Guard B (`wasm32` clean `web`) still passes — `wire` must NOT gain `application` or `adapters` deps.

- [x] **Task 7 — Wire Cargo.toml dependency updates**
  - [x] Update `crates/wire/Cargo.toml`:
    ```toml
    [dependencies]
    ideapot-kernel = { workspace = true }
    serde = { workspace = true, features = ["derive"] }
    serde_json = { workspace = true }
    uuid = { workspace = true, features = ["serde"] }
    ```
    Note: `serde_derive` is NOT needed as a separate dependency — `serde = { features = ["derive"] }` re-exports the derive macros. Do NOT add `serde_derive`.
  - [x] `serde`, `serde_json`, and `uuid` (with `serde` feature) are already workspace dependencies in the root `Cargo.toml` — verified during story creation. No changes to root `Cargo.toml` needed.

- [x] **Task 8 — Cleanup + verification**
  - [x] Update `crates/application/src/ports/mod.rs` with `pub mod identity;` and re-exports.
  - [x] Update `crates/application/src/lib.rs` with `IdentityPort`, `Principal` re-exports.
  - [x] Ensure `cargo test --workspace` passes (all existing tests + new tests).
  - [x] Ensure `cargo xtask verify` passes (no gate changes in this story — no ATDD required, no gate flips).
  - [x] No changes to `crates/kernel/` — kernel primitives are frozen from 1.2.
  - [x] No changes to `crates/domain/` — domain is pure and unaware of wire DTOs.
  - [x] Guard A, Guard B, DomainDepPurity, clippy all pass.
  - [x] Push deferred items to `deferred-work.md` with citations:
    - Wire→domain translation layer (server-side mapping `CommentAddedWire` ↔ `CommentAdded`) deferred until composition root lands (1.7a+).
    - SSE transport implementation (endpoints, `EventSource`, streaming) → **Story 3.1**.
    - Real `IdentityPort` OIDC adapter → **Story 4.1**.
    - Populating `ProvenanceCausation` fields → **Epic 5/10**.
    - Populating `CostAttribution` fields → **Epic 5/11**.
    - Populating `SourceCapability` fields → **Epic 3/11**.
  - [x] **Verify wasm32 compile (AC1 proof):** Guard B wasm32 dep-tree analysis passes. `cargo check --target wasm32-unknown-unknown` fails due to pre-existing kernel uuid `v4` feature needing a randomness source — not introduced by 1.5a; documented in deferred-work.md.
  - [x] **Verify green tree:** `cargo test --workspace` (88 tests pass), `cargo xtask verify` (ALL GUARDS PASSED), Guard A, Guard B, DomainDepPurity, clippy on wire+application pass. Pre-existing clippy issue in adapters/pg/ledger.rs not from this story.

## Dev Notes
### ATDD Artifacts (generated 2026-06-29 — overrides "no ATDD" default)

> Story 1.5a is NOT in `sprint-status.yaml#atdd_required` (Dev Note 12 / Testing-requirements
> line say "no ATDD scaffolds"). Red-phase scaffolds were nonetheless generated on **explicit
> user override** of that default. They COMPLEMENT the story's Task-5 standard tests — on
> implementation, lift the scaffold bodies into the always-on suite the story prescribes and
> drop the `atdd_red` feature. See the checklist for the full AC→test traceability.

- **Checklist:** `_bmad-output/test-artifacts/atdd-checklist-1-5a-wire-envelope-forward-reserved-event-fields.md`
- **Wire red scaffolds (15 tests):** `crates/wire/tests/atdd_red_wire_envelope.rs` (+ `atdd_red` feature + serde/serde_json/uuid dev-deps in `crates/wire/Cargo.toml`)
- **Identity red scaffolds (2 tests):** `crates/application/tests/atdd_red_identity.rs` (uses the pre-existing `atdd_red` feature)
- **Golden vectors:** `crates/wire/tests/golden/{wire_envelope,durable_frame}.json`
- **Verified:** feature-off `cargo test --workspace --no-run` green; wire feature-on `E0432` RED (`ideapot_wire::{WireEnvelope, …}` unresolved).

**Two preflight findings the scaffolds surface — read before implementing:**

1. **`RecordedEventWire` & `CommandWire` cannot derive `Eq`.** Both hold a
   `payload: serde_json::Value`, and `serde_json::Value: !Eq` (f64 NaN). Derive **`PartialEq`
   only** on those two types (the story's `#[derive(Eq)]` will not compile). All other wire
   types keep `Eq`. The scaffolds compare via `assert_eq!` (needs `Debug + PartialEq`, never
   `Eq`), so they pass under the PartialEq-only derive.
2. **cargo 1.96 defect: newly-added integration tests for `ideapot-application` do not link the
   crate-under-test** (reproduced post-clean; existing application tests compile fine; a trivial
   new `use ideopot_application::Actor;` fails with `unresolved ideopot_application`; `-p
   ideopot-application` and `--features ideopot-application/atdd_red` also fail). Likely cause:
   the application↔adapters dev-dependency cycle. **Green-phase workaround:** lift the identity
   tests into an inline `#[cfg(test)] mod tests` in `src/ports/identity.rs` or
   `src/testkit/identity_stub.rs` (the 1-1b "preferred permanent home" — sidesteps the bug), or
   append them to an existing application test file. `cargo test --workspace` is unaffected for
   the feature-off path. Details: checklist §7 R4.


### Disaster-prevention flags (read before coding)

1. **`wire` depends on `kernel` ONLY.** The wire crate is adapter-free and domain-free (CONVENTIONS.md dependency rule). Adding `application` or `domain` as a dependency will break Guard B (wasm32 clean web) and violate the layering discipline. _[Source: CONVENTIONS.md line 40; architecture.md D31.]_
2. **`serde_json` is LEGAL in `wire` but BANNED in `domain`.** Pattern-0 forbids `serde_json` in the domain crate (clippy.toml deny-set). The wire crate is explicitly the serde boundary — wire DTOs serialize with serde, domain types serialize with the canonical codec. Do not confuse the two serialization paths. _[Source: architecture.md Pattern-0; clippy.toml.]_
3. **Wire DTOs are NOT canonical types.** Wire DTOs (`CommentAddedWire`, `ActorWire`, etc.) are the over-the-wire JSON representation. They are distinct from:
   - The canonical codec types (`CanonicalBytes`, `CanonicalEncode`) in `kernel` — used for hashing.
   - The domain types (`CommentAdded`, `DomainEvent`) — the authoritative in-memory representation.
   Translation between wire DTOs and domain types happens at the server/adapter boundary (NOT in this story). _[Source: CONVENTIONS.md Optimistic/Authoritative table.]_
4. **Do NOT modify golden vectors or the hash-chain.** The canonical codec and golden vectors in `domain/tests/golden/` are frozen from 1.2. The wire envelope is a separate serialization concern. No changes to `crates/kernel/` at all. _[Source: Story 1.2 completion notes.]_
5. **`Actor` already exists in `kernel/hashchain.rs`.** `ActorKind {Agent, Human, System}`, `Actor {kind, id}`, and `ActorId = String` are defined in `kernel`. The wire DTO `ActorWire` is the serde-serializable wire representation. `Principal` in the `IdentityPort` reuses the existing `Actor` from kernel — never defines a parallel type. _[Source: kernel/src/hashchain.rs lines 19–30.]_
6. **NO `#[serde(flatten)]` or `extra` map on reserved fields (preflight consensus).** Forward compatibility uses additive `#[serde(default)]` fields — new fields are added to the reserved structs in later epics; older binaries silently ignore unknown JSON keys (serde default behavior when `deny_unknown_fields` is NOT set). Do NOT add `extra: serde_json::Map<String, Value>` — it causes `Value: !Eq` (compile failure on `Eq` derive), creates a field-promotion hazard during rolling deploys, and blocks `deny_unknown_fields` on containing structs. _[Preflight consensus: Winston, Amelia, Murat, John — unanimous. See AC2 scope clarification.]_
7. **`skip_serializing_if = "Option::is_none"` on reserved fields.** When reserved fields are `None`, they must NOT appear in the serialized JSON. This keeps the wire format compact and prevents consumer confusion. Test this explicitly. _[Source: AC2 "initially empty".]_
8. **SSE types are TYPES ONLY.** No `EventSource`, no HTTP endpoints, no `actix-web` / `axum` SSE handlers. The `DurableFrame` / `EphemeralFrame` types define the contract; the transport lands in Story 3.1. _[Source: scope reconciliation note above.]_
9. **Remove obsolete 1.1a tracer types.** `CommentWire { body: String }`, `EnvelopeKind`, `CommentReferencePort`, `CommentReferenceService`, `CommentReferenceStubAdapter` — all of these exist only for the 1.1a layer-compose smoke path. The real command handler (`handle_command`) and domain events (`AddComment`/`CommentAdded`) have superseded them since 1.3a. Clean removal is safe. _[Source: crates/wire/src/lib.rs; crates/application/src/lib.rs line 31–41; crates/adapters/src/comment_reference_stub.rs.]_
10. **Guard B still enforced.** After adding `serde`/`serde_json` to `wire`, verify `web` can still build for `wasm32` without pulling in `adapters` or `application`. The `serde` + `serde_json` crates are wasm-compatible. _[Source: xtask Guard B check.]_
11. **`Decimal` on the wire is a STRING, not a number.** `reputation_score` in `CommentAddedWire` uses `String` (not `f64`, not `Decimal`). The wire format avoids float/Decimal serde ambiguity by transmitting decimals as their string representation. Parsing happens at the server boundary. _[Source: architecture.md D11 no-float; CONVENTIONS.md.]_
12. **No ATDD required for this story.** Story 1.5a is NOT in the `atdd_required` map in sprint-status.yaml. Standard tests suffice. _[Source: sprint-status.yaml atdd_required section.]_ **Update (2026-06-29):** red-phase ATDD scaffolds were nonetheless generated on explicit user override — see the `### ATDD Artifacts` section above for paths, the two preflight findings (Eq/!Eq on `Value`-bearing DTOs; the cargo 1.96 new-test-target linkage defect), and the activation/lift guide.
13. **No gate registry changes.** This story does not flip any gate or add any new gate. No two-pole tests needed. _[Source: gate registry analysis — no gate bears on wire envelope types.]_
14. **`Principal` is NOT `Clone` by derivation of `Actor` in kernel.** Check that `Actor` derives `Clone` (it does: `kernel/hashchain.rs` line 27). `Principal` should derive `Clone, Debug, PartialEq, Eq` to match the kernel `Actor` derive set. _[Source: kernel/src/hashchain.rs.]_
15. **Pin SSE tag values with `#[serde(rename = "...")]` (preflight consensus).** Every SSE frame variant must have an explicit `#[serde(rename)]` to decouple the wire contract from Rust variant names. Without this, renaming a Rust variant silently breaks the wire protocol. Use snake_case tag values: `"durable"`, `"ephemeral"`, `"presence"`, `"generation_token"`, `"conflict_notice"`. Golden vector tests catch drift. _[Preflight consensus: Winston — unanimous.]_
16. **`command_id` lives on `WireEnvelope` only — NOT on `CommandWire` (preflight consensus).** The envelope owns routing/idempotency metadata; the command DTO owns domain payload. Duplicating `command_id` in both creates a disagreement risk (which does the server trust?). `CommandWire` should have `schema_version`, `kind`, `payload` — no `command_id`. _[Preflight consensus: Winston, Amelia — no objection.]_
17. **`DurableFrame.event_id` and `RecordedEventWire.event_id` serve different layers.** The outer `DurableFrame.event_id` is the SSE reconnect cursor (authoritative for `Last-Event-ID`). The inner `RecordedEventWire.event_id` is the domain-level event identity. They carry the same value but are kept separate to avoid coupling SSE transport to the event store's identity scheme. Document this in a doc comment on `DurableFrame`. _[Preflight consensus: Amelia, Winston.]_
18. **`IdentityPort` will grow additively.** When OIDC lands (E4), `Principal` will likely gain fields (claims, scopes, session ID). Design `Principal` for additive growth — `actor` remains the core, additional fields arrive as `Option<T>`. If `IdentityPort` ever needs to become async (e.g., token-refresh check), that's a breaking change to every consumer — record this constraint. Synchronous is correct for now (OIDC adapter pre-resolves in middleware). _[Preflight consensus: Winston.]_

### Architecture compliance

- **Dependency rule:** `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`. Wire gets `serde`/`serde_json` but no `domain`/`application`/`adapters` deps. _[Source: CONVENTIONS.md line 40; architecture.md D31.]_
- **Port naming:** `IdentityPort` — `NounPort` shorthand per CONVENTIONS.md. File is `identity.rs`. _[Source: CONVENTIONS.md Pattern-6.]_
- **Wire DTO naming:** `NounWire` — `CommentAddedWire`, `ActorWire`, `RecordedEventWire`, `CommandWire` etc. _[Source: CONVENTIONS.md line 8.]_
- **D45:** SSE envelope is a tagged union `DurableFrame{event_id:seq}` (sets `id:`) vs `EphemeralFrame{Presence|GenerationToken|ConflictNotice}` (no `id:`). _[Source: architecture.md AR-7.]_
- **D5/D25/D26:** Browser↔server = Leptos server fns + SSE (down) + POST (up) over HTTP/2. Types defined here; transport in E3. _[Source: architecture.md AR-7.]_
- **No `async`:** IdentityPort is synchronous — it resolves the principal from already-available request context (e.g., a parsed JWT claim). No I/O in the hot path.
- **Per-binary builds:** `cargo build -p server` / `-p daemon` / `-p cli` — never `--workspace`. _[Source: architecture.md D27.]_

### Previous-story intelligence (1.4)

- **Testkit pattern:** Fakes share state via `Arc<Mutex<...>>`. The `DevStubIdentity` is simpler — it holds a `Principal` directly (no interior mutability needed since it's read-only).
- **Gate registry discipline:** No gate changes in 1.5a. No two-pole tests needed.
- **`parking_lot::Mutex`** already in `application/Cargo.toml` dev-deps.
- **`async-trait`** is used for async port traits. `IdentityPort` is synchronous (no `async-trait` needed).
- **Dev agent model used in 1.4:** openai-codex/gpt-5.5.

### Current wire crate state (to be replaced)

The wire crate (`crates/wire/src/lib.rs`) currently contains:
```rust
pub use ideapot_kernel;

pub struct CommentWire {
    pub body: String,
}

pub enum EnvelopeKind {
    Comment(CommentWire),
}
```
Dependencies: `ideapot-kernel` only. This is a throwaway from Story 1.1a's layering tracer and must be completely replaced.

### Callers of throwaway types (must update/remove)

1. **`crates/application/src/lib.rs` line 31:** `use ideapot_wire::CommentWire;` — used by `CommentReferenceService::record()`.
2. **`crates/adapters/src/comment_reference_stub.rs`:** Implements `CommentReferencePort` using `CommentWire`.
3. **`crates/adapters/src/lib.rs`:** Declares `pub mod comment_reference_stub;`.
4. **`crates/application/src/ports/mod.rs` line 23:** Declares `CommentReferencePort` trait.
5. **`crates/application/tests/comment_reference_integration.rs`:** Integration test for the `CommentReference` smoke path.
6. ~~`crates/application/tests/ping_integration.rs`~~ — already removed in a prior story (no action needed).

All of these are 1.1a/1.2-era layering tracer code that was superseded by the real `AddComment` command handler (1.3a). Safe to remove entirely — the `handle_command` → `decide` → `evolve` path is the authoritative code path now.

### Testing requirements (preflight consensus: ~14 tests)

- **No ATDD scaffolds.** Story 1.5a is not in `atdd_required`.
- **Wire tests (`cargo test -p ideapot-wire`):** ~12 tests in `crates/wire/tests/`:
  - 6 round-trip happy-path tests (envelope with/without reserved fields, SSE durable, SSE ephemeral variants, recorded event, command wire)
  - 4 negative deserialization tests (malformed JSON, missing required field, wrong field type, unknown SSE discriminant)
  - 2 SSE tag pinning tests (verify `serde(rename)` produces correct tag values, not Rust variant names)
  - 1 forward-compatibility test (unknown JSON keys silently ignored — proves `deny_unknown_fields` is NOT set)
  - 2 golden vector snapshots (fully-populated `WireEnvelope`, `SseFrame::Durable`) in `crates/wire/tests/golden/`
- **Identity tests (`cargo test -p ideapot-application`):** 2 tests in `crates/application/tests/identity_port.rs` (NOT in `wire/tests/` — wire cannot import application):
  - `dev_stub_returns_fixed_principal`
  - `principal_uses_existing_kernel_actor`
- **Regression:** `cargo test --workspace` must pass — all existing tests including 1.2 golden vectors, 1.3a command handler, 1.3b determinism, 1.4 projection gate.
- **wasm32 proof:** `cargo check --target wasm32-unknown-unknown -p ideapot-wire` and `-p ideapot-web` must pass.
- **Guard verification:** Guard A, Guard B, DomainDepPurity, clippy, `cargo xtask verify` all pass.

### Out of scope (do NOT do here — push to the named story)

- Wire→domain translation (server-side `CommentAddedWire` ↔ `CommentAdded` mapping) → **1.7a or later** (composition root).
- SSE transport (HTTP endpoint, `EventSource`, streaming) → **Story 3.1**.
- Real OIDC `IdentityPort` adapter → **Story 4.1**.
- Notification contract → **Story 1.5b** (NEXT story).
- ContentRenderPort → **Story 1.6**.
- Populating reserved fields → **Epics 3/5/10/11**.
- Shared Renderer → **1.6**.
- Composition root wiring → **1.7a or later**.

### Project Structure Notes

- **New files:**
  - `crates/wire/src/lib.rs` — **rewritten** (envelope, DTOs, SSE frame types, reserved fields — no `extra` map, no `serde(flatten)`)
  - `crates/application/src/ports/identity.rs` — `IdentityPort` trait, `Principal` type
  - `crates/application/src/testkit/identity_stub.rs` — `DevStubIdentity` dev-stub
  - `crates/wire/tests/envelope_round_trip.rs` — round-trip + negative deser + tag pinning + forward-compat tests
  - `crates/wire/tests/golden/*.json` — golden vector snapshots for wire format stability
  - `crates/application/tests/identity_port.rs` — IdentityPort dev-stub tests (NOT in `wire/tests/` — wire cannot import application)

- **Modified files:**
  - `crates/wire/Cargo.toml` — add `serde`, `serde_json`, `uuid/serde` deps
  - `crates/application/src/ports/mod.rs` — add `pub mod identity;`, re-exports; remove `CommentReferencePort`
  - `crates/application/src/lib.rs` — add `IdentityPort`/`Principal` re-exports; remove `CommentReferenceService`, `use ideapot_wire::CommentWire;`
  - `crates/application/src/testkit/mod.rs` — add `pub mod identity_stub;`
  - `crates/adapters/src/lib.rs` — remove `pub mod comment_reference_stub;`
  - `_bmad-output/implementation-artifacts/deferred-work.md` — append deferred items
  - `_bmad-output/implementation-artifacts/sprint-status.yaml` — status update

- **Removed files:**
  - `crates/adapters/src/comment_reference_stub.rs` — obsolete 1.1a tracer adapter
  - `crates/application/tests/comment_reference_integration.rs` — obsolete tracer test
  - (`crates/application/tests/ping_integration.rs` — already removed in a prior story, no action needed)

- **Unchanged (per scope):**
  - `crates/kernel/` — frozen from 1.2
  - `crates/domain/` — pure domain, unaware of wire DTOs
  - `crates/server/`, `crates/daemon/`, `crates/cli/`, `crates/web/` — no changes
  - `crates/application/src/services/command_handler.rs` — unchanged
  - `crates/application/src/projections/` — unchanged
  - `migrations/` — no new migrations
  - `xtask/src/gates/mod.rs` — unchanged (no gate flips)
  - `xtask/src/main.rs` — unchanged (no new PCs)

- **Dependency rule:** `wire` deps: `kernel` + `serde` + `serde_json` + `uuid/serde`. No new crate-level dependencies for `application`. Guard A/B must stay green.

### Latest tech information

- **Rust 1.96 stable** — `serde` 1.x and `serde_json` 1.x are stable and widely used. No special features needed.
- **`serde` derive** — `#[derive(Serialize, Deserialize)]` requires `serde = { features = ["derive"] }`.
- **`#[serde(flatten)]`** — **NOT USED** (preflight consensus). Causes `Value: !Eq`, perf cost, rolling-deploy hazard. Use additive `#[serde(default)]` fields instead.
- **`#[serde(tag = "field")]`** — internally tagged enum representation. Used for SSE frame and ephemeral frame discriminants. Confirmed stable. Combine with `#[serde(rename = "...")]` on each variant to pin wire tag values.
- **`#[serde(rename = "...")]`** — pins the serialized name of an enum variant or struct field. Use snake_case for SSE frame types to decouple from Rust naming.
- **`#[serde(skip_serializing_if = "Option::is_none")]`** — standard serde attribute for omitting `None` fields.
- **`uuid` serde feature** — `uuid = { features = ["serde"] }` enables `Serialize`/`Deserialize` for `Uuid`. The crate already uses `uuid` via workspace.
- **wasm32 compat** — `serde` and `serde_json` are wasm-compatible. Adding them to `wire` does not break Guard B.

## References

- _[epics.md#Story-1.5a lines 445–459]_ — AC1–AC2 verbatim; versioned wire envelope, SSE tagged union, reserved provenance/cost/source-capability fields.
- _[epics.md#Epic-1 lines 317–320]_ — Epic 1 overview; "reserves the seams later epics depend on" including wire-envelope fields.
- _[epics.md#Story-Level-Refinements lines 303–313]_ — "Born-early seams" rule: wire seams land with their first consumer; envelope + reserved fields stay in E1 (1.5a); IdentityPort seam stays in E1.
- _[architecture.md AR-7]_ — Transport & real-time: SSE (down) + POST (up), `DurableFrame{event_id:seq}` vs `EphemeralFrame{Presence|GenerationToken|ConflictNotice}`, tagged union.
- _[architecture.md D5/D25/D26/D45]_ — Transport decisions: SSE, typed RPC, reconnect via Last-Event-ID.
- _[architecture.md D31]_ — Hexagonal ports & adapters: dependency rule, port inventory (IdentityPort listed).
- _[CONVENTIONS.md line 8]_ — Wire DTO naming: `NounWire`.
- _[CONVENTIONS.md line 40]_ — Dependency rule: `kernel ← wire ← {domain, ports} ← application`.
- _[deferred-work.md]_ — "Wire envelope (CommandWire, XxxWire DTOs), SSE tagged union, forward-reserved fields → Story 1.5a" (deferred from 1.3a).
- _[1-4 story]_ — previous story: projections, testkit patterns, gate discipline.
- _[kernel/src/hashchain.rs lines 19–30]_ — Existing `Actor{kind,id}`, `ActorKind`, `ActorId`.
- _[crates/wire/src/lib.rs]_ — Current throwaway `CommentWire`/`EnvelopeKind` to be replaced.

## Dev Agent Record

### Agent Model Used

anthropic/claude-opus-4-6

### Debug Log References

- Golden vector `durable_frame.json` key order mismatch: `serde_json::json!` macro serializes `serde_json::Value` map keys in alphabetical order. Regenerated golden vector to match actual serde output (`{"body":"hi","comment_id":7}` not `{"comment_id":7,"body":"hi"}`).
- `clippy::disallowed_types` bans `serde_json::Value` workspace-wide. Wire crate legitimately uses `Value` for generic payloads (`RecordedEventWire.payload`, `CommandWire.payload`). Per-field and per-struct `#[allow]` not respected by clippy for this lint. Applied crate-level `#![allow(clippy::disallowed_types)]` with comment explaining wire is the serde boundary.
- wasm32 `cargo check` fails for both `ideapot-kernel` and `ideapot-wire` due to uuid `v4` feature requiring randomness source. Pre-existing issue from kernel's uuid dep (not introduced by 1.5a). Guard B uses `cargo tree` analysis (passes), not `cargo check`.
- Pre-existing clippy `redundant_closure` in `adapters/pg/ledger.rs:223` — not from this story.

### Completion Notes List

- ✅ **Task 1–3:** Rewrote `crates/wire/src/lib.rs` — versioned `WireEnvelope<T>` with `WIRE_SCHEMA_VERSION=1`, three forward-reserved field types (`ProvenanceCausation`, `CostAttribution`, `SourceCapability`) as additive `#[serde(default)]` structs, wire DTOs (`CommentAddedWire`, `ActorWire`, `RecordedEventWire`, `CommandWire`), SSE tagged union (`SseFrame`, `DurableFrame`, `EphemeralFrame` with `PresenceWire`, `GenerationTokenWire`, `ConflictNoticeWire`). All serde attributes per spec. `RecordedEventWire`/`CommandWire` derive `PartialEq` only (not `Eq`) due to `serde_json::Value` payload.
- ✅ **Task 4:** Created `IdentityPort` trait + `Principal` type in `application/ports/identity.rs`. Created `DevStubIdentity` dev-stub in `application/testkit/identity_stub.rs`. Wired into `ports/mod.rs`, `testkit/mod.rs`, `lib.rs` re-exports.
- ✅ **Task 5:** Lifted 15 ATDD red-phase scaffold tests into always-on `crates/wire/tests/envelope_round_trip.rs`: 6 round-trip, 4 negative, 2 tag pinning, 1 forward-compat, 2 golden vectors. Removed `atdd_red_wire_envelope.rs` and `atdd_red` feature from wire crate.
- ✅ **Task 5b:** Created 2 identity port tests in `crates/application/tests/identity_port.rs`. Removed `atdd_red_identity.rs`.
- ✅ **Task 6:** Removed obsolete 1.1a tracer types: `CommentWire`, `EnvelopeKind`, `CommentReferencePort`, `CommentReferenceService`, `StubCommentReferenceAdapter`, `comment_reference_integration.rs`. All callers updated.
- ✅ **Task 7:** Promoted `serde`, `serde_json`, `uuid` from dev-deps to deps in wire Cargo.toml. Removed `atdd_red` feature.
- ✅ **Task 8:** All gates pass (`cargo xtask verify` ALL GUARDS PASSED). 88 workspace tests pass. Guard B wasm32 dep-tree clean. Deferred items pushed to `deferred-work.md`. No changes to kernel or domain.

### File List

**New:**
- `crates/wire/src/lib.rs` — rewritten (versioned envelope, DTOs, SSE frame types)
- `crates/application/src/ports/identity.rs` — `IdentityPort` trait, `Principal` type
- `crates/application/src/testkit/identity_stub.rs` — `DevStubIdentity` dev-stub
- `crates/wire/tests/envelope_round_trip.rs` — 15 wire serialization tests (lifted from ATDD)
- `crates/application/tests/identity_port.rs` — 2 identity port tests

**Modified:**
- `crates/wire/Cargo.toml` — promoted serde/serde_json/uuid to deps, removed atdd_red feature
- `crates/application/src/ports/mod.rs` — added `pub mod identity;`, `IdentityPort`/`Principal` re-exports, removed `CommentReferencePort`
- `crates/application/src/lib.rs` — added `IdentityPort`/`Principal` re-exports, removed `CommentReferenceService`/`CommentWire` imports
- `crates/application/src/testkit/mod.rs` — added `pub mod identity_stub;`
- `crates/adapters/src/lib.rs` — removed `pub mod comment_reference_stub;`
- `crates/wire/tests/golden/durable_frame.json` — regenerated (key order fix)
- `_bmad-output/implementation-artifacts/deferred-work.md` — appended 1.5a deferred items
- `_bmad-output/implementation-artifacts/sprint-status.yaml` — status: in-progress → review

**Removed:**
- `crates/adapters/src/comment_reference_stub.rs` — obsolete 1.1a tracer adapter
- `crates/application/tests/comment_reference_integration.rs` — obsolete 1.1a tracer test
- `crates/wire/tests/atdd_red_wire_envelope.rs` — ATDD scaffold (lifted to always-on suite)
- `crates/application/tests/atdd_red_identity.rs` — ATDD scaffold (lifted to always-on suite)

### Change Log

- **2026-06-30:** Story 1.5a implementation complete. Versioned wire envelope, forward-reserved fields, wire DTOs, SSE tagged union types, IdentityPort seam + dev-stub, 17 tests (15 wire + 2 identity). Removed obsolete 1.1a tracer types and callers. ATDD scaffolds lifted into always-on test suite. All gates pass.

- **2026-06-30 (review cycle):** Applied all 21 code-review patch findings. Highlights: made `IdentityPort` async with `#[async_trait]` and added `DevStubIdentity::unauthenticated()`; introduced typed wire enums (`ActorKindWire`, `CommentVisibilityWire`, `PresenceStateWire`); added `DurableFrame::new` invariant constructor and `ProvenanceCausation::try_new` length bound; documented envelope/CommandWire authority split; expanded negative, boundary, forward-compat, and `WireEnvelope<serde_json::Value>` tests; documented `serde_json::Value` map-key ordering and conditional `Eq` derive. Spec code blocks updated to match implementation. `cargo test --workspace` passes (108 tests). Clippy clean for `ideapot-wire`; remaining warnings are pre-existing in `kernel`/`adapters`.

### Review Findings

Generated by code review on 2026-06-30.

#### Decision needed

(none)

#### Patch

- [x] [Review][Patch] Spec/code drift: `SseFrame` and `DurableFrame` derive `Eq` in spec but only `PartialEq` in code [`crates/wire/src/lib.rs:163`, `:181`]
- [x] [Review][Patch] Spec/code drift: `WireEnvelope.command_id` has undocumented `#[serde(default)]` [`crates/wire/src/lib.rs:31`]
- [x] [Review][Patch] Spec/code drift: `PresenceWire.region_id` has undocumented serde omission attributes [`crates/wire/src/lib.rs:211`]
- [x] [Review][Patch] Crate-level `#![allow(clippy::disallowed_types)]` is too broad [`crates/wire/src/lib.rs:2`]
- [x] [Review][Patch] `CommandWire` duplicates envelope-level `schema_version`/`kind` [`crates/wire/src/lib.rs:142`]
- [x] [Review][Patch] `DurableFrame` has two `event_id` fields with no equality invariant [`crates/wire/src/lib.rs:181`]
- [x] [Review][Patch] Nested internally-tagged enums are a serde footgun [`crates/wire/src/lib.rs:163`]
- [x] [Review][Patch] Enum-like wire fields are plain `String` (no type safety) [`crates/wire/src/lib.rs:107`, `:99`, `:207`]
- [x] [Review][Patch] `IdentityPort` is sync while docs warn it will likely need async [`crates/application/src/ports/identity.rs:15`]
- [x] [Review][Patch] `ProvenanceCausation.cause_event_ids` is unbounded [`crates/wire/src/lib.rs:64`]
- [x] [Review][Patch] `command_wire_round_trip` uses fragile substring assertion [`crates/wire/tests/envelope_round_trip.rs:173`]
- [x] [Review][Patch] `WireEnvelope<T>` derives `Eq` misleadingly when `T` is `serde_json::Value` [`crates/wire/src/lib.rs:29`]
- [x] [Review][Patch] `command_id: None` serializes as JSON `null` while reserved `None` fields are omitted [`crates/wire/src/lib.rs:32`]
- [x] [Review][Patch] Empty reserved structs serialize as empty JSON objects when `Some` [`crates/wire/src/lib.rs:39`]
- [x] [Review][Patch] Forward-compatibility test only covers `ProvenanceCausation` [`crates/wire/tests/envelope_round_trip.rs:184`]
- [x] [Review][Patch] Negative deserialization coverage is narrow [`crates/wire/tests/envelope_round_trip.rs:270`]
- [x] [Review][Patch] No boundary/extremity tests for numeric and string fields [`crates/wire/tests/envelope_round_trip.rs`]
- [x] [Review][Patch] `DevStubIdentity` cannot exercise unauthenticated path [`crates/application/src/testkit/identity_stub.rs:16`]
- [x] [Review][Patch] No test exercises `WireEnvelope<serde_json::Value>` [`crates/wire/tests/envelope_round_trip.rs`]
- [x] [Review][Patch] `serde_json::Value` map keys sort alphabetically — document it [`crates/wire/tests/golden/durable_frame.json`]
- [x] [Review][Patch] Module doc says "Dependencies: kernel only" but `wire` also depends on `serde`/`serde_json`/`uuid` [`crates/wire/src/lib.rs:4`]

#### Defer

- [x] [Review][Defer] `uuid v4` feature breaks real `wasm32-unknown-unknown` build [`Cargo.toml:63`, `deferred-work.md`] — pre-existing

#### Dismissed

- Public API breakage without deprecation — the removed items were explicitly throwaway 1.1a tracer types; no downstream consumers exist.
