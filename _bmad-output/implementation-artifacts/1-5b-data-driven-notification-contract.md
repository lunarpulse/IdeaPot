---
baseline_commit: f0eaae9cfe283ebc5bf8f49e81b6eb4e498a1cd8
---

# Story 1.5b: Data-driven Notification contract

Status: done

## Story

As a platform engineer,
I want the Notification payload defined once as data-driven,
So that every later epic that notifies (E3 delivery, E8 lazy-consensus, E11) emits without re-opening the port.

> **Eighth implementation story of Epic 1 — the notification contract seam.** Stories 1.1a/1.1b stood up the workspace, lints, layering guards, and the fail-closed gate registry. Story 1.2 built the canonical codec, golden vectors, and per-stream hash-chain. Story 1.3a built the pure `decide`/`evolve` Decider, the ledger ports, and the Postgres adapter. Story 1.3b completed the determinism substrate with ClockPort/RngPort/IdPort, the clock-freeze primitive, and the replay panic-adapter. Story 1.4 built disposable projections. Story 1.5a defined the versioned wire envelope, SSE frame types, forward-reserved fields, the `IdentityPort` seam, and the real wire DTOs. **1.5b now defines the data-driven notification payload contract** — `kind` + structured body — so that later epics (E3, E8, E11) can emit notifications without editing the port. The delivery-status FSM and fault adapter land at the first consumer (Story 3.5). _[Source: epics.md#Story-1.5b lines 461–471; architecture.md D9/D55/Port-Signature Discipline; Epic Design Notes "Notification payload is data-driven".]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — this is the contract.)_

**AC1 — Data-driven notification payload without port edits**
**Given** the Notification contract (`application/ports/notification.rs`)
**When** a new notification kind is later needed
**Then** it is expressible as a **data-driven payload** (`kind` + structured body) **without editing the port** — a test adds a kind and touches no port file (the FSM + fault adapter are built at first consumer, Story 3.5).

_[Source: epics.md#Story-1.5b lines 467–471.]_

> **Scope reconciliation — read before any task.**
> 1. **This story defines the PAYLOAD CONTRACT only.** The `NotificationPort` trait is declared here (so later stories import it), but the delivery-status FSM (`Queued / Sent / Delivered / Confirmed / Failed`) is defined here as a type only — the FSM state machine, the actual notification adapter (`adapters/notify`), the `DeliveryFaultPort`, and the conformance suite are ALL deferred to Story 3.5 (E3). This story is the "capture-early" seam; 3.5 is the "enforce" consumer.
> 2. **The payload is data-driven: `kind` + structured body.** `NotificationKind` is an opaque string newtype — NOT a closed enum. New kinds are added by constructing a `NotificationKind` value with any string. The structured body is a map of string keys to typed values. This design ensures E3/E8/E11 can define new notification kinds without touching `notification.rs`. _[Source: epics.md Epic Design Notes line 291: "Notification payload is data-driven (kind + structured body), defined once — never a per-feature enum that re-opens the port across E3/E8/E11".]_
> 3. **`DeliveryStatus` enum is defined here as a type.** Architecture D55 and the Port-Signature Discipline specify the FSM states (`Queued / Sent / Delivered / Confirmed / Failed`). These types are defined here so 3.5 can import them. The behavioral contract (only `Confirmed` counts as consent for D9 lazy-consensus) is the adapter's responsibility in 3.5.
> 4. **`NotificationPort` trait is async.** Following the `IdentityPort` pattern from 1.5a — async from the start so the adapter (email, push, webhook) doesn't force a breaking change on every consumer.
> 5. **Testkit stub in `application/testkit/`.** A `StubNotificationPort` that records calls for assertion in tests — same pattern as `DevStubIdentity` from 1.5a. The test-double-quality fault adapter (`DeliveryFaultPort`) is separate and deferred to 3.5.
> 6. **No domain changes.** The notification payload is a port-layer concern in `application/ports/`. Domain events for delivery receipts (`DeliveryConfirmed`, `DeliveryFailed`) are domain-level facts that land in 3.5 alongside the adapter.
> 7. **No wire changes.** Wire DTOs for notification transport (if any) land with the adapter in 3.5 or when the SSE notification stream is wired.
> 8. **No new migrations.** `migrations/0005_notify.sql` (delivery-receipt facts) lands in 3.5.
> 9. **No gate changes.** No gate flips, no new registry entries. The `delivery_fault_seam_shared` gate is seeded in 3.5.
> 10. **No `serde` on port types.** Notification port types are application-layer types used for in-process port calls. Serde derives are the wire/adapter's concern. Domain enums carry no `serde`/`sqlx` derives (Pattern-0). Port types follow the same discipline unless they need serde for a specific reason.

## Tasks / Subtasks

- [x] **Task 1 — Define the data-driven notification payload types (AC1)**
  - [x] Create `crates/application/src/ports/notification.rs`. Define:
    ```rust
    use std::collections::BTreeMap;

    /// Notification kind identifier — an opaque string discriminator.
    ///
    /// New kinds are additive data, NOT enum variants. Any epic can construct
    /// a `NotificationKind` without editing this file. Examples of kinds that
    /// later epics will define:
    /// - E3: `"item_awaiting_response"`, `"delivery_receipt"`
    /// - E8: `"lazy_consensus_pending"`, `"lazy_consensus_passed"`
    /// - E11: `"session_config_changed"`, `"cost_ceiling_reached"`
    ///
    /// This is the key design: the port is agnostic to the kind value.
    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    pub struct NotificationKind(String);

    impl NotificationKind {
        pub fn new(kind: impl Into<String>) -> Self {
            Self(kind.into())
        }

        pub fn as_str(&self) -> &str {
            &self.0
        }
    }

    impl std::fmt::Display for NotificationKind {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(&self.0)
        }
    }
    ```
  - [x] Define the structured notification body:
    ```rust
    /// A typed value in a notification body.
    ///
    /// Covers the primitive types needed for structured notification data.
    /// Adapters translate these to their transport format (JSON, protobuf, etc.).
    ///
    /// Composite types (List, Map) are excluded by design: notifications are
    /// atomic per-recipient events. Aggregation of multiple notifications is a
    /// read-side concern (Story 3.6 inbox / "While You Slept" recap).
    /// Timestamps are `Integer(epoch_ms)` per D3/D9/D36. Float is excluded
    /// per D11. Adding a variant later is a compatible change.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum FieldValue {
        Text(String),
        Integer(i64),
        Bool(bool),
    }

    /// Structured notification body — a map of string keys to typed values.
    ///
    /// The body content is defined per-kind by the producing epic, not by the port.
    /// The port (and its adapters) treat the body as opaque structured data.
    #[derive(Debug, Clone, PartialEq, Eq, Default)]
    pub struct NotificationBody {
        fields: BTreeMap<String, FieldValue>,
    }

    impl NotificationBody {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn with_field(mut self, key: impl Into<String>, value: FieldValue) -> Self {
            self.fields.insert(key.into(), value);
            self
        }

        pub fn get(&self, key: &str) -> Option<&FieldValue> {
            self.fields.get(key)
        }

        pub fn fields(&self) -> &BTreeMap<String, FieldValue> {
            &self.fields
        }

        pub fn is_empty(&self) -> bool {
            self.fields.is_empty()
        }
    }
    ```
  - [x] Define the full notification payload:
    ```rust
    /// Data-driven notification payload.
    ///
    /// The combination of `kind` + `body` expresses any notification type
    /// without editing the port trait. The port is agnostic to the kind value
    /// and body content — it routes and delivers the payload as-is.
    ///
    /// Architecture D55: the delivery-status FSM (`Queued → Sent → Delivered →
    /// Confirmed → Failed`) is the adapter's concern (Story 3.5). This story
    /// defines only the payload contract and the status types.
    ///
    /// `recipient_id` is a stable actor identifier as returned by `IdentityPort`
    /// (not an email address, display name, or push token). The adapter resolves
    /// this ID to a delivery target. Singular (not `Vec`) because D9 requires
    /// per-member delivery tracking — broadcast is the caller's loop.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct NotificationPayload {
        pub kind: NotificationKind,
        pub body: NotificationBody,
        pub recipient_id: String,
    }
    ```

- [x] **Task 2 — Define the delivery status FSM types (AC1, architecture D55)**
  - [x] Define the delivery status enum in `notification.rs`:
    ```rust
    /// Delivery status FSM states.
    ///
    /// Architecture D55 + Port-Signature Discipline: `Ok(())` ≠ delivered.
    /// Only `Confirmed` (an inbound positive ack from the recipient)
    /// satisfies the D9 "silence ≠ yes" consent gate for lazy-consensus.
    ///
    /// The FSM transitions and fault injection are built in Story 3.5.
    /// This story defines the states as types.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum DeliveryStatus {
        Queued,
        Sent,
        Delivered,
        Confirmed,
        Failed,
    }
    ```

- [x] **Task 3 — Define `NotificationPort` trait + error type (AC1)**
  - [x] Define the port trait and error type in `notification.rs`:
    ```rust
    use async_trait::async_trait;

    /// Error type for notification operations.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum NotificationError {
        /// The notification could not be queued (transport failure, etc.).
        QueueFailed(String),
    }

    impl std::fmt::Display for NotificationError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::QueueFailed(reason) => write!(f, "notification queue failed: {reason}"),
            }
        }
    }

    impl std::error::Error for NotificationError {}

    /// Port for delivering notifications with delivery tracking.
    ///
    /// The port is agnostic to notification kinds — it accepts any
    /// `NotificationPayload` and returns the **initial** `DeliveryStatus`
    /// (typically `Queued`). Delivery progression (`Queued → Sent →
    /// Delivered → Confirmed`) is tracked by the adapter and surfaced as
    /// domain events (`DeliveryConfirmed` / `DeliveryFailed`) to the ledger
    /// (Pattern 3 — never live state). The lazy-consensus fold reads those
    /// events; it never re-queries this port for current status. Do NOT add
    /// a `check_status()` method — that would violate Pattern 3.
    ///
    /// Architecture D55: the delivery-status FSM is the adapter's concern.
    /// Story 3.5 builds the real adapter with the FSM, `DeliveryFaultPort`,
    /// and the conformance suite. Until then, the testkit stub records calls.
    ///
    /// Port-Signature Discipline: the return type is `DeliveryStatus`, NOT
    /// `Ok(())`. The adapter must surface whether the notification was queued,
    /// sent, or failed — `Ok(())` would hide the delivery semantics that D9
    /// lazy-consensus depends on.
    #[async_trait]
    pub trait NotificationPort: Send + Sync {
        async fn notify(
            &self,
            payload: NotificationPayload,
        ) -> Result<DeliveryStatus, NotificationError>;
    }
    ```

- [x] **Task 4 — Wire into `application/ports/mod.rs` and `application/lib.rs`**
  - [x] Add `pub mod notification;` to `crates/application/src/ports/mod.rs`.
  - [x] Add re-exports:
    ```rust
    pub use notification::{
        DeliveryStatus, FieldValue, NotificationBody, NotificationError, NotificationKind,
        NotificationPayload, NotificationPort,
    };
    ```
  - [x] Add re-exports to `crates/application/src/lib.rs`:
    ```rust
    pub use ports::notification::{
        DeliveryStatus, FieldValue, NotificationBody, NotificationError, NotificationKind,
        NotificationPayload, NotificationPort,
    };
    ```

- [x] **Task 5 — Create testkit stub `StubNotificationPort` (AC1)**
  - [x] Create `crates/application/src/testkit/notification_stub.rs`:
    ```rust
    use std::sync::Arc;
    use parking_lot::Mutex;
    use async_trait::async_trait;
    use crate::ports::notification::{
        DeliveryStatus, NotificationError, NotificationPayload, NotificationPort,
    };

    /// Stub NotificationPort that records all calls for test assertion.
    ///
    /// Returns a configurable `DeliveryStatus` (default: `Queued`).
    /// Tests inspect `calls()` to verify notification payloads.
    pub struct StubNotificationPort {
        calls: Arc<Mutex<Vec<NotificationPayload>>>,
        status: DeliveryStatus,
    }

    impl StubNotificationPort {
        pub fn new() -> Self {
            Self {
                calls: Arc::new(Mutex::new(Vec::new())),
                status: DeliveryStatus::Queued,
            }
        }

        pub fn with_status(mut self, status: DeliveryStatus) -> Self {
            self.status = status;
            self
        }

        pub fn calls(&self) -> Vec<NotificationPayload> {
            self.calls.lock().clone()
        }
    }

    impl Default for StubNotificationPort {
        fn default() -> Self {
            Self::new()
        }
    }

    #[async_trait]
    impl NotificationPort for StubNotificationPort {
        async fn notify(
            &self,
            payload: NotificationPayload,
        ) -> Result<DeliveryStatus, NotificationError> {
            self.calls.lock().push(payload);
            Ok(self.status)
        }
    }
    ```
  - [x] Add `pub mod notification_stub;` to `crates/application/src/testkit/mod.rs`.

- [x] **Task 6 — Tests (AC1: the "new kind without port edit" proof)**
  - [x] Create notification port tests. Use inline `#[cfg(test)] mod tests` in `notification.rs` or the existing application test infrastructure (following the 1.5a identity test pattern):
    - `new_kind_without_port_edit` — the core AC1 proof: construct a `NotificationKind::new("future_epic_kind")` and a `NotificationPayload` with a custom body, send it through the `StubNotificationPort`, assert it was recorded with correct `kind` AND `body` field values (round-trip proof). The test adds a kind not defined in `notification.rs` and touches no port file — proving the contract is data-driven. The compilation itself is the structural proof: if `NotificationKind` were a closed enum, this test would not compile without editing the port file.
    - `notification_body_builder` — construct a `NotificationBody` with mixed field types (`Text`, `Integer`, `Bool`), verify field access works and `is_empty` returns correctly. Use an **exhaustive match** on `FieldValue` (no wildcard `_` arm) so that adding a variant later forces the test to be updated. Assert that `fields()` returns keys in sorted order (BTreeMap determinism invariant from Pattern-1 — if someone swaps to HashMap, this test catches it).
    - `stub_returns_configurable_status` — verify `StubNotificationPort::with_status(DeliveryStatus::Confirmed)` returns `Confirmed`, and default returns `Queued`.
    - `delivery_status_values_distinct` — verify all five `DeliveryStatus` variants are distinct (the FSM states must be distinguishable for the D9 consent gate).
    - `notification_kind_display` — verify `NotificationKind::new("test").to_string()` returns `"test"` (the display/debug representation is the kind string).
    - `stub_records_multiple_calls` — send 3 different notifications through the stub, verify all 3 are recorded in order.

- [x] **Task 7 — Cleanup + verification**
  - [x] Ensure `cargo test --workspace` passes (all existing tests + new tests).
  - [x] Ensure `cargo xtask verify` passes (no gate changes in this story).
  - [x] No changes to `crates/kernel/` — kernel primitives are frozen.
  - [x] No changes to `crates/domain/` — domain is pure and unaware of notification port.
  - [x] No changes to `crates/wire/` — wire DTOs are unchanged.
  - [x] Guard A, Guard B, DomainDepPurity, clippy all pass.
  - [x] Push deferred items to `deferred-work.md` with citations:
    - `NotificationPort` delivery-status FSM implementation (adapter, conformance suite, `DeliveryFaultPort`) → **Story 3.5**.
    - `migrations/0005_notify.sql` (delivery-receipt facts) → **Story 3.5**.
    - `DeliveryFaultPort` (drop/delay/reorder fault injection) → **Story 3.5**.
    - `delivery_fault_seam_shared` gate registry entry → **Story 3.5**.
    - Notification wire DTOs (if needed for transport) → **Story 3.5 or 3.6**.
    - Domain events `DeliveryConfirmed`/`DeliveryFailed` → **Story 3.5**.

### Review Findings

_Code review (2026-06-30) — Blind Hunter, Edge Case Hunter, Acceptance Auditor. 0 decision-needed, 0 patch, 5 defer, 10 dismissed as noise. Post-review: 2 defer items applied (see below), 3 remain deferred._

- [x] [Review][Defer] `StubNotificationPort` cannot return `Err(NotificationError)` [crates/application/src/testkit/notification_stub.rs:60] — deferred, real but non-blocking; no AC requires error-path simulation in the testkit stub, consistent with `DevStubIdentity`'s always-succeeds pattern; fault injection is explicitly `DeliveryFaultPort` territory (Story 3.5)
- [x] [Review][Defer] `NotificationBody::fields()` returns `&BTreeMap<String, FieldValue>`, leaking the internal collection type [crates/application/src/ports/notification.rs:95] — deferred, minor encapsulation gap; current shape is required by the Task 6 BTreeMap-ordering test, an iterator-returning accessor would be a compatible follow-up
- [x] [Review][Defer] `NotificationKind::new` / `NotificationBody::with_field` accept empty strings/keys with no validation [crates/application/src/ports/notification.rs:36, crates/application/src/ports/notification.rs:86] — deferred, not spec-required; validation responsibility likely belongs to the producing epic, not this contract-only story
- [x] [Review][Applied] `FieldValue` lacks ergonomic `From<&str>`/`From<i64>`/`From<bool>` conversions — **fixed**: added `From<&str>`, `From<String>`, `From<i64>`, `From<bool>` impls for `FieldValue` [crates/application/src/ports/notification.rs:68-90]; `cargo test -p ideapot-application` (40 passed) + `cargo clippy -p ideapot-application --all-targets` clean
- [x] [Review][Applied] `DeliveryStatus` lacks a `Display` impl for human-readable logging — **fixed**: added `Display` impl (lowercase state labels: queued/sent/delivered/confirmed/failed) [crates/application/src/ports/notification.rs:166-177]; `cargo test -p ideapot-application` (40 passed) + `cargo clippy -p ideapot-application --all-targets` clean

## Dev Notes

### Disaster-prevention flags (read before coding)

1. **`NotificationKind` MUST be an opaque string newtype, NOT a closed enum.** The entire point of this story is that new kinds are data, not code changes. A closed `enum NotificationKind { ItemAwaiting, LazyConsensus, ... }` would re-introduce the exact problem the architecture forbids: "never a per-feature enum that re-opens the port across E3/E8/E11". _[Source: epics.md Epic Design Notes line 291.]_
2. **Do NOT build the delivery FSM behavior.** Story 3.5 builds the FSM transitions, the fault adapter (`DeliveryFaultPort`), the conformance suite, and the real `NotificationPort` adapter (`adapters/notify`). This story defines only the types (states as an enum, port trait as a trait). _[Source: epics.md#Story-1.5b AC: "the FSM + fault adapter are built at first consumer, Story 3.5"; epics.md#Story-3.5.]_
3. **Do NOT add `serde` derives to notification port types.** Port types are in-process contracts. Serialization is the adapter/wire layer's concern. Following Pattern-0 discipline: domain enums carry no `serde`/`sqlx` derives; port types follow the same rule. If the adapter needs serde, it defines its own wire DTOs (e.g., `NotificationPayloadWire` in `adapters/notify`). _[Source: architecture.md Pattern-0; Pattern-5 (wire DTOs).]_
4. **`NotificationPort` is async.** Same rationale as `IdentityPort` in 1.5a — the real adapter (email, push, webhook) will perform I/O. Making the port async from the start avoids a breaking change on every consumer when 3.5 lands. _[Source: 1.5a Dev Note 18; architecture.md D30 "async ports use `async-trait`".]_
5. **Port-Signature Discipline: return `DeliveryStatus`, NOT `Ok(())`.** The architecture explicitly calls this out: "`NotificationPort` exposes a delivery-status FSM. `Ok(())` ≠ delivered." The return type must surface whether the notification was queued/sent/failed. The D9 lazy-consensus guarantee depends on this. _[Source: architecture.md Port-Signature Discipline line 337; D55.]_
6. **`FieldValue` is `Text | Integer | Bool` only — no Float, no List, no Map.** Float is excluded per D11 (no float in consensus-adjacent paths); use `Text(String)` for decimal representations. Composite types (List, Map) are excluded by design: notifications are atomic per-recipient events, and aggregation of multiple notifications is a read-side concern (Story 3.6 inbox). Timestamps are `Integer(epoch_ms)` per D3/D9/D36. Adding a variant later is a compatible change (new enum arm, no serde at this layer), but existing tests use exhaustive `match` to surface the addition explicitly. _[Source: architecture.md D11; D3/D9/D36 integer-ms pattern; preflight review.]_
7. **`BTreeMap` for the body, NOT `HashMap`.** `BTreeMap` has deterministic iteration order (keys sorted). Even though notification bodies are not hashed or canonically serialized (they're port-layer data), deterministic ordering prevents test flakiness and is consistent with the project's determinism discipline. _[Source: architecture.md Pattern-1 (map key order).]_
8. **No ATDD required for this story.** Story 1-5b is NOT in the `atdd_required` map in sprint-status.yaml. Standard tests suffice. _[Source: sprint-status.yaml atdd_required section.]_
9. **No gate registry changes.** This story does not flip any gate or add any new gate. The `delivery_fault_seam_shared` gate is seeded in Story 3.5. _[Source: gate registry analysis; Epic Design Notes "Murat's two conditional ACs" — delivery_fault_seam_shared is a 3.5 concern.]_
10. **`parking_lot::Mutex` for the stub.** The testkit already uses `parking_lot::Mutex` (from 1.3b/1.4). The `StubNotificationPort` follows the same `Arc<Mutex<Vec<...>>>` pattern as the existing fakes. _[Source: crates/application/Cargo.toml dev-deps; testkit pattern from 1.3b/1.4.]_
11. **`recipient_id` is a stable actor identifier `String`, singular, not an `Actor` or `Principal`.** The value is the stable actor ID as returned by `IdentityPort` — not an email, display name, or push token. The adapter resolves this ID to a delivery target. It is singular (not `Vec<String>`) because D9 requires per-member delivery tracking: if `notify()` accepted a list and returned a single `DeliveryStatus`, you could never know which member's delivery was confirmed. Broadcast is the caller's loop (the application iterates over affected members and calls `notify()` per member). _[Source: architecture.md D9 per-member predicate; D55 per-member FSM; separation of concerns.]_
12. **Do NOT define notification kinds in `notification.rs`.** The whole point is that kinds live outside the port file. Tests should construct kinds inline (`NotificationKind::new("test_kind")`). If later epics want to define well-known kinds as constants, they do so in their own modules (e.g., `application/services/` or `domain/`), never in `ports/notification.rs`.

### Architecture compliance

- **Dependency rule:** `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`. No new crate dependencies. `notification.rs` uses only `std::collections::BTreeMap`, `async_trait`, and `parking_lot` (already in Cargo.toml). _[Source: CONVENTIONS.md line 40; architecture.md D31.]_
- **Port naming:** `NotificationPort` — `NounPort` shorthand per CONVENTIONS.md. File is `notification.rs`. _[Source: CONVENTIONS.md Pattern-6.]_
- **Port-Signature Discipline:** return type is `Result<DeliveryStatus, NotificationError>`, not `Result<(), ...>`. _[Source: architecture.md Port-Signature Discipline.]_
- **D55:** Delivery FSM states `{ Queued / Sent / Delivered / Confirmed / Failed }` defined as types. Only `Confirmed` satisfies D9 consent — documented in the enum's doc comment. _[Source: architecture.md D55.]_
- **D9:** "silence ≠ yes" — the notification contract enables this by requiring delivery tracking, not fire-and-forget. The actual enforcement is in 3.5 + E8. _[Source: architecture.md D9.]_
- **Per-binary builds:** `cargo build -p server` / `-p daemon` / `-p cli` — never `--workspace`. _[Source: architecture.md D27.]_

### Previous-story intelligence (1.5a)

- **Port definition pattern:** `IdentityPort` in `application/ports/identity.rs` with `#[async_trait]` and a testkit stub (`DevStubIdentity`) in `application/testkit/identity_stub.rs`. Follow the same file layout and naming.
- **Re-export pattern:** Port types re-exported from both `ports/mod.rs` and `application/lib.rs`.
- **Testkit stub pattern:** Simple struct holding state via `Arc<Mutex<...>>` (or direct field for read-only stubs). `StubNotificationPort` holds recorded calls.
- **No gate changes in 1.5a.** Same in 1.5b — no gates to flip.
- **`async-trait`** is already a dependency of the application crate.
- **Dev agent model used in 1.5a:** anthropic/claude-opus-4-6.

### Git intelligence (recent commits)

- **Commit pattern:** Commit messages use the story key as the message body (e.g., `1-5a-wire-envelope-forward-reserved-event-fields`).
- **Files created/modified in 1.5a:** `wire/src/lib.rs` (rewritten), `application/src/ports/identity.rs` (new), `application/src/testkit/identity_stub.rs` (new), `application/tests/identity_port.rs` (new), `application/src/ports/mod.rs` (updated), `application/src/lib.rs` (updated), `application/src/testkit/mod.rs` (updated).
- **Code patterns:** Port traits use `#[async_trait]`, derive `Send + Sync`. Error types implement `Display` + `Error`. Testkit stubs implement the port trait with recorded-call semantics.

### Testing requirements (~6 tests)

- **No ATDD scaffolds.** Story 1-5b is not in `atdd_required`.
- **Notification tests:** ~6 tests verifiable at the application layer:
  1. `new_kind_without_port_edit` — core AC1 proof; assert kind AND body field values round-trip through stub
  2. `notification_body_builder` — body construction, field access, exhaustive `FieldValue` match (no wildcard), BTreeMap key ordering assertion
  3. `stub_returns_configurable_status` — stub status configuration
  4. `delivery_status_values_distinct` — FSM state distinctness
  5. `notification_kind_display` — string representation
  6. `stub_records_multiple_calls` — ordered call recording
- **Regression:** `cargo test --workspace` must pass — all existing tests including 1.2–1.5a.
- **Guard verification:** Guard A, Guard B, DomainDepPurity, clippy, `cargo xtask verify` all pass.

### Out of scope (do NOT do here — push to the named story)

- Delivery-status FSM implementation (state transitions, timeouts) → **Story 3.5**
- Real `NotificationPort` adapter (`adapters/notify`) → **Story 3.5**
- `DeliveryFaultPort` (fault injection: drop/delay/reorder) → **Story 3.5**
- `delivery_fault_seam_shared` gate registry entry → **Story 3.5**
- `migrations/0005_notify.sql` (delivery-receipt facts) → **Story 3.5**
- Domain events (`DeliveryConfirmed`, `DeliveryFailed`) → **Story 3.5**
- Notification wire DTOs → **Story 3.5 or 3.6**
- Notifications inbox / "While You Slept" UI → **Story 3.6**
- Lazy-consensus delivery-confirmation consumption → **Epic 8**
- Frozen-window suppression gate → **Epic 11**

### Project Structure Notes

- **New files:**
  - `crates/application/src/ports/notification.rs` — `NotificationKind`, `NotificationBody`, `FieldValue`, `NotificationPayload`, `DeliveryStatus`, `NotificationError`, `NotificationPort` trait
  - `crates/application/src/testkit/notification_stub.rs` — `StubNotificationPort`

- **Modified files:**
  - `crates/application/src/ports/mod.rs` — add `pub mod notification;`, re-exports
  - `crates/application/src/lib.rs` — add notification type re-exports
  - `crates/application/src/testkit/mod.rs` — add `pub mod notification_stub;`
  - `_bmad-output/implementation-artifacts/deferred-work.md` — append deferred items
  - `_bmad-output/implementation-artifacts/sprint-status.yaml` — status update

- **Unchanged (per scope):**
  - `crates/kernel/` — frozen
  - `crates/domain/` — pure domain, unaware of notification port
  - `crates/wire/` — no wire changes
  - `crates/adapters/` — no adapter changes
  - `crates/server/`, `crates/daemon/`, `crates/cli/`, `crates/web/` — no changes
  - `migrations/` — no new migrations
  - `xtask/src/gates/mod.rs` — no gate flips

- **Dependency rule:** No new crate dependencies. `notification.rs` uses `async_trait` and `std::collections::BTreeMap` (both already available). The stub uses `parking_lot::Mutex` (already in dev-deps). Guard A/B must stay green.

### References

- _[epics.md#Story-1.5b lines 461–471]_ — AC1 verbatim; data-driven payload, `kind` + structured body, no port edits, FSM deferred to 3.5.
- _[epics.md#Epic-Design-Notes line 291]_ — "Notification payload is data-driven (kind + structured body), defined once — never a per-feature enum that re-opens the port across E3/E8/E11."
- _[architecture.md D9]_ — Lazy-consensus requires delivery-confirmed receipts; `NotificationDelivered` is a per-member predicate.
- _[architecture.md D55]_ — Shared `NotificationPort` delivery FSM; only `Confirmed` is consent; `DeliveryFaultPort` shared by E3 + E8.
- _[architecture.md Port-Signature Discipline line 337]_ — `NotificationPort` exposes a delivery-status FSM; `Ok(())` ≠ delivered.
- _[architecture.md D31 Port inventory]_ — `NotificationPort` (D9 delivery) listed in the port inventory.
- _[architecture.md project structure line 546]_ — `NotificationPort` listed in `application/ports/`.
- _[epics.md#Story-3.5 lines 785–803]_ — Delivery-confirmed notification infrastructure (first consumer of this contract).
- _[1-5a story]_ — previous story: port definition pattern, testkit stub pattern, `async_trait` usage.
- _[CONVENTIONS.md]_ — Port naming (`NounPort`), forbidden verbs, dependency rule.

## Dev Agent Record

### Agent Model Used

zai/glm-5.2

### Debug Log References

- (none) — no debugging iterations required. All 6 new tests passed on first run; `cargo test --workspace` (114 passed / 4 ignored / 0 failed) and `cargo xtask verify` (ALL GUARDS PASSED) were green on first execution.

### Completion Notes List

- **AC1 satisfied.** The notification payload is data-driven: `NotificationKind` is an opaque string newtype (`NotificationKind::new(impl Into<String>)`), NOT a closed enum. New kinds are additive data — `new_kind_without_port_edit` constructs a kind defined nowhere in `notification.rs` and round-trips it through the stub, touching no port file. The compilation itself is the structural proof: a closed enum would fail to compile this test without editing the port.
- **Payload contract only — FSM behavior deferred to 3.5.** Defined as types here: `NotificationKind`, `FieldValue` (`Text`/`Integer`/`Bool` only — no Float per D11, no List/Map by design), `NotificationBody` (`BTreeMap` for deterministic ordering per Pattern-1), `NotificationPayload` (singular `recipient_id` per D9 per-member tracking), `DeliveryStatus` (5 states as a type), `NotificationError`, and the `NotificationPort` trait. No FSM transitions, no adapter, no `DeliveryFaultPort`.
- **Port-Signature Discipline upheld.** `NotificationPort::notify()` returns `Result<DeliveryStatus, NotificationError>`, NOT `Result<(), ...>` — surfaces the delivery semantics D9 lazy-consensus depends on. Port is `async` (async-trait) from the start, mirroring `IdentityPort` (1.5a).
- **No serde on port types** (Pattern-0). No gate changes. No domain/wire/kernel/adapters changes. No new crate dependencies (`async_trait` + `parking_lot` already present; `BTreeMap` is std).
- **Testkit stub** `StubNotificationPort` records calls via `Arc<parking_lot::Mutex<Vec<NotificationPayload>>>` and returns a configurable `DeliveryStatus` (default `Queued`) — same pattern as the 1.3b/1.4/1.5a fakes.
- **6 tests added** in `crates/application/tests/notification_port.rs` (1.5a integration-test pattern): `new_kind_without_port_edit`, `notification_body_builder` (exhaustive `FieldValue` match — no wildcard; BTreeMap ordering assertion), `stub_returns_configurable_status`, `delivery_status_values_distinct`, `notification_kind_display`, `stub_records_multiple_calls`.
- **Verification:** `cargo test --workspace` → 114 passed, 4 ignored (Pg Docker tests), 0 failed. `cargo xtask verify` → ALL GUARDS PASSED (Guard A, Guard B, DomainDepPurity, f64 grep, license-header, gate-registry consistency, clippy positive-controls). `cargo clippy -p ideapot-application --all-targets` → clean.
- **Deferred items** pushed to `deferred-work.md` with Story 3.5 citations (FSM adapter, `DeliveryFaultPort`, `delivery_fault_seam_shared` gate, `migrations/0005_notify.sql`, domain events, wire DTOs).

### File List

- `crates/application/src/ports/notification.rs` — NEW. `NotificationKind`, `FieldValue`, `NotificationBody`, `NotificationPayload`, `DeliveryStatus`, `NotificationError`, `NotificationPort` trait.
- `crates/application/src/testkit/notification_stub.rs` — NEW. `StubNotificationPort` (records calls, configurable status).
- `crates/application/tests/notification_port.rs` — NEW. 6 AC1-proof tests.
- `crates/application/src/ports/mod.rs` — MODIFIED. `pub mod notification;` + re-exports.
- `crates/application/src/lib.rs` — MODIFIED. notification type re-exports.
- `crates/application/src/testkit/mod.rs` — MODIFIED. `pub mod notification_stub;`.
- `_bmad-output/implementation-artifacts/deferred-work.md` — MODIFIED. appended Story 1.5b deferred items (3.5 citations).
- `_bmad-output/implementation-artifacts/sprint-status.yaml` — MODIFIED. status `ready-for-dev` → `in-progress` → `review`.
- `_bmad-output/implementation-artifacts/1-5b-data-driven-notification-contract.md` — MODIFIED. frontmatter `baseline_commit`, task checkboxes, Dev Agent Record, Change Log, Status.

## Change Log

- 2026-06-30: Implemented Story 1.5b — data-driven notification payload contract. Added the `NotificationPort` seam: `NotificationKind` opaque string newtype + structured `NotificationBody`/`FieldValue` + `NotificationPayload`, `DeliveryStatus` FSM states as types, `NotificationError`, and the async `NotificationPort` trait returning `DeliveryStatus` (Port-Signature Discipline, not `Ok(())`). Added `StubNotificationPort` testkit fake. 6 AC1-proof tests; full workspace suite + `cargo xtask verify` green. FSM behavior, real adapter, `DeliveryFaultPort`, `delivery_fault_seam_shared` gate, and `migrations/0005_notify.sql` all deferred to Story 3.5.
