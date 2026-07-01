# Deferred Work

Tracking items deferred from reviews. Pre-existing, out-of-scope, or lower-priority work surfaced but not actioned in the originating story.

## Deferred from: code review of 1-1a-workspace-scaffold-determinism-lints-the-layering-tracer (2026-06-23)

- Pattern-0 deny-set omits `std::fs::read_dir` and `std::time::SystemTime::elapsed` [`clippy.toml:5-23`] — faithfully implements the spec's exact clippy.toml block, which itself omits them; real determinism holes but a spec/architecture-level gap, not a deviation from the story contract. Resolve by updating the Pattern-0 spec then the deny-set.
- Ping tracer domain logic lacks input/overflow guards (whitespace-only `tag` accepted; `pong_count += 1` can overflow/panic under debug) [`crates/domain/src/lib.rs:50,70`] — throwaway tracer code replaced by the real reference aggregate in Story 1.2; not production logic.
- `kernel` declares `sha2` as a dependency but does not re-export it [`crates/kernel/src/lib.rs`] — no consumer needs the hashing primitive in 1.1a; re-export (or remove the dep) when hashing lands in Story 1.2 / 1.3a.
- License-header walker is fragile: only scans `.rs`/`.toml` (vendored C/JS/Python would bypass), silently skips unreadable dirs/files, and has no symlink-cycle guard [`xtask/src/main.rs:292-316`] — no vendored source exists yet; harden when real vendoring lands (codex C in Story 5.3b).
- Not all domain types are re-exported via `application` [`crates/application/src/lib.rs:8`] — a future adapter needing a domain type not in the explicit re-export would be forced to add a direct `domain` dependency (the edge Guard A forbids). Revisit when real adapters land.
- `cli ping` exits 0 on "not yet wired" [`crates/cli/src/main.rs`] — inconsistent with other unknown subcommands (which exit 1); tracer stub behavior.

## Deferred from: Story 1.3a — append-only event ledger (2026-06-27)

- `ClockPort`/`RngPort`/`IdPort`, clock-freeze primitive, replay panic-adapter → **Story 1.3b** _[epics.md#Story-1.3b]_
- Disposable projections, `0002_projections.sql`, drop→rebuild→byte-identical gate → **Story 1.4** _[epics.md#Story-1.4]_
- Wire envelope (`CommandWire`, `XxxWire` DTOs), SSE tagged union, forward-reserved fields → **Story 1.5a** _[epics.md#Story-1.5a]_
- Process managers (`react(event) -> Vec<Command>` sagas, D34) → **Epic 5 onwards**
- Upcaster machinery (only `schema_version` field shipped; machinery on first real migration) _[architecture.md D13]_
- `LedgerPortConformance` gate flip Pending → Implemented pending two-pole mutation evidence (P1-B02) — mutant adapter that swallows 40001 must turn the conformance suite RED; flip gate only after that evidence is wired _[xtask/src/gates/mod.rs LedgerPortConformance entry]_
- `recorded_at` / `event_id` not stored as separate DB columns in the Pg adapter — currently derived from `stream_version` on read. Add explicit columns (`event_id BIGINT`, `recorded_at TIMESTAMPTZ`) in a subsequent migration when `ClockPort`/`IdPort` land in 1.3b. _[crates/adapters/src/pg/ledger.rs load_events_from_pool]_
- Pg integration tests (`pg_conformance_suite`, `pg_real_unique_constraint_dedup`, hash-chain tests) are `#[ignore]`d pending CI Docker availability — verify in first CI environment with a Postgres service container _[crates/adapters/tests/pg_ledger.rs]_
- `.sqlx/` offline query cache not populated (runtime-only queries used in adapter, not compile-time `sqlx::query!` macros). Populate cache with `cargo sqlx prepare` when a real Postgres is available in CI _[crates/adapters/src/pg/ledger.rs]_

## Deferred from: code review of 1-3a-append-only-event-ledger (2026-06-27, Chunk 1)

- No backoff between SSI/version conflict retries — handler immediately retries in a tight loop; under contention this can amplify serialization failures. Add jittered backoff for production. [`command_handler.rs retry loop`]
- `parent_id` not validated against existing `comment_ids` — `decide()` passes `parent_id: Option<u64>` through without checking referential integrity. Domain business rule not required by current AC. [`domain/src/substrate/mod.rs`]
- Pub fields on `CommentThreadState` — `version` and `comment_ids` are `pub`, allowing mutation outside `evolve`. Encapsulation refinement; handler needs read access cross-crate. [`domain/src/substrate/mod.rs:26-33`]
- No timeout on async port calls — `load_events`/`append` can hang indefinitely. Timeout policy belongs at composition root / tower layer, not in the port trait. [`ports/ledger.rs`]
- Pg adapter `let _ = tx.rollback().await;` discards rollback errors in error paths. Benign in practice; log the error for observability. [`adapters/src/pg/ledger.rs`]
- `parse_actor_kind` defaults unknown strings to `ActorKind::Human` — could mask corrupt/mismigrated data. Return an error or log a warning on unknown values. [`adapters/src/pg/ledger.rs`]

## Deferred from: code review of 1-3a-append-only-event-ledger (2026-06-27, Chunk 2)

- SSI 40001 on `begin()`/`SET TRANSACTION` — unlikely paths but not checked for `is_ssi_conflict`. [`adapters/src/pg/ledger.rs:99-106`]
- u64→i64 cast safety — multiple `as i64`/`as u64` truncating casts throughout the adapter. Unreachable with <9.2×10¹⁸ events. [`adapters/src/pg/ledger.rs`]
- `row.get` panics on corrupt/NULL data — use `try_get` for defensive parsing. [`adapters/src/pg/ledger.rs load_events_from_pool`]
- Pg test coverage gaps — no real SSI 40001 test, no UNIQUE constraint race test, no `lookup_idempotent` Pg test, no actor kind round-trip test. Pending Docker CI availability. [`adapters/tests/pg_ledger.rs`]
- No read-path hash-chain verification — load path doesn't re-verify `event_hash`/`prev_hash` against stored `payload`. Future verification infrastructure (Story 1.4+). [`adapters/src/pg/ledger.rs`]
- Empty append skips `processed_commands` — empty events vec returns `Ok` without idempotency record. Handler's D4 single-event guard prevents this path. [`adapters/src/pg/ledger.rs:91-96`]

## Deferred from: Story 1.3b — determinism ports (2026-06-27)

- **Full structural two-pole for clock-port wiring blocked on composition root (1.7a).** The `clock_rng_id_two_pole_rejects_mutant` test proves the handler is downstream of the port value (passing `recorded_at`/`event_id_start` flows through), but cannot structurally prove the handler cannot call `SystemTime::now()` internally — that requires the composition root wiring `ClockPort` as the exclusive time source. When the server crate lands (1.7a), add a structural Guard that the server binary injects `ClockPort` and does not call `SystemTime::now()` directly. _[xtask/src/gates/mod.rs PortClockRngIdDeterminism; two-pole test comment in xtask/tests/determinism_two_pole.rs]_
- **Handler signature unchanged — `CommandInput` still takes `event_id_start: EventId` and `recorded_at: i64` as plain values, not port references.** Refactoring the handler to accept `&dyn ClockPort` / `&dyn IdPort` directly deferred until the composition root (server/daemon) crate exists and needs the ports wired. The current design (ports called at the edge, values passed as `CommandInput` fields) is correct and matches D30. _[architecture.md D30; story 1.3b scope reconciliation note]_
- **Real `SystemClock` and real `UuidId` adapters** (reading `SystemTime::now()` and calling `Uuid::new_v4()`) deferred until the composition root wires them (Story 1.7a). The `FakeClock`/`FakeId` fakes cover all testing needs for 1.3b; the real adapters are trivial 1-liners that belong in the server/daemon crate. _[architecture.md D31]_
- **`recorded_at` / `event_id` as explicit Pg columns** — the Pg adapter still derives `event_id` from `stream_version` on read. When the composition root lands and the server wires `IdPort`, add an explicit `event_id BIGINT` column to the events table in a schema migration. _[crates/adapters/src/pg/ledger.rs; deferred from 1.3a]_

## Deferred from: Story 1.4 — disposable projections (2026-06-29)

- **Pg projection adapter (`PgProjectionWriter`/`PgProjectionReader`)** — deferred until Pg integration tests are available in CI. The in-memory gate proves fold determinism, not SQL round-trip behavior. _[Story 1.4 Dev Notes; architecture.md D20]_
- **Projection-in-transaction** — writing projections atomically with event appends inside the SERIALIZABLE transaction is deferred until the Pg adapter is extended. `LedgerWriterPort::append()` remains unstable for this extension; the Pg adapter will need to call `application/projections/` fold logic inside the transaction or accept precomputed projection data. _[Story 1.4 Dev Notes; architecture.md D1]_
- **Pg round-trip byte-identity test** — `INSERT → SELECT → DROP TABLE → re-INSERT → SELECT` on Pg projection tables, comparing `comment_count`, `last_recorded_at`, sorted `author_ids`, and `reducer_version` while excluding `rebuilt_at`. Belongs with the Pg projection adapter story. _[Story 1.4 Task 9; migrations/0002_projections.sql]_
- **Incremental projection fold (`apply`)** — full-replay `ProjectionFold::fold` is sufficient for 1.4. Add an O(1) per-event apply path when projection-in-transaction lands. _[Story 1.4 Dev Notes]_
- **Additional projections** — canvas, provenance, cost, and other richer read models remain deferred to their feature epics. _[Story 1.4 Out of scope]_

## Deferred from: code review of story-1.4 (2026-06-29)

- **Signed SQL columns vs unsigned Rust projection fields** — `comment_count BIGINT` (Pg i64) backs `CommentThreadSummary.comment_count: u64`; `reducer_version INTEGER` (Pg i32) backs `reducer_version: u32` [`migrations/0002_projections.sql:18-21`]. Postgres has no unsigned integer types, so a count above i64::MAX or a version above i32::MAX would overflow on round-trip through the (deferred) Pg adapter. Unreachable today (reducer_version=1, comment counts small). Reconcile when the Pg projection adapter lands: bound-check on write or document the invariant. _[from: code review of 1-4-disposable-projections-drop-rebuild-byte-identical (2026-06-29)]_

## Deferred from: Story 1.5a — wire envelope & forward-reserved event fields (2026-06-30)

- **Wire→domain translation layer** — server-side mapping `CommentAddedWire` ↔ `CommentAdded` deferred until composition root lands. _[Story 1.7a+; architecture.md D31]_
- **SSE transport implementation** — HTTP endpoint, `EventSource`, streaming over the `DurableFrame`/`EphemeralFrame` types defined here. → **Story 3.1** _[architecture.md AR-7, D45]_
- **Real `IdentityPort` OIDC adapter** — `DevStubIdentity` is the only implementation until E4. → **Story 4.1** _[architecture.md D31]_
- **Populating `ProvenanceCausation` fields** — causation event IDs, originator, DAG edges. → **Epic 5/10** _[epics.md]_
- **Populating `CostAttribution` fields** — model_id, token_count. → **Epic 5/11** _[epics.md]_
- **Populating `SourceCapability` fields** — source_ref for access inheritance. → **Epic 3/11** _[epics.md]_
- **wasm32 `cargo check` for uuid `v4` feature** — `uuid` with `v4` feature requires a randomness source on `wasm32-unknown-unknown` (`js`, `rng-getrandom`, or `rng-rand`). Pre-existing issue from kernel's uuid dep (not introduced by 1.5a). Guard B (cargo tree analysis) passes; actual wasm compilation needs uuid `js` feature or narrower kernel uuid features. _[kernel/Cargo.toml; root Cargo.toml uuid features]_
- **Pre-existing clippy `redundant_closure` in pg adapter** — `crates/adapters/src/pg/ledger.rs:223` has a `|e| LedgerWriteError::StorageError(e)` that clippy flags as redundant. Not introduced by 1.5a. _[adapters/src/pg/ledger.rs]_

## Deferred from: Story 1.5b — data-driven notification contract (2026-06-30)

This story defined the notification PAYLOAD CONTRACT only (the "capture-early" seam). All behavior lands at the first consumer (Story 3.5) — the "enforce" story.

- **`NotificationPort` delivery-status FSM implementation** — the `Queued → Sent → Delivered → Confirmed → Failed` state machine, the real adapter (`adapters/notify`), and the conformance suite. → **Story 3.5** _[epics.md#Story-3.5]_
- **`DeliveryFaultPort`** — drop/delay/reorder fault injection for the two-pole mutation gate (P1-B01/B02). → **Story 3.5** _[architecture.md D55]_
- **`delivery_fault_seam_shared` gate registry entry** — seeded by 3.5; this story made no gate changes. → **Story 3.5**
- **`migrations/0005_notify.sql`** — delivery-receipt facts as ledger rows. → **Story 3.5**
- **Domain events `DeliveryConfirmed`/`DeliveryFailed`** — domain-level facts land alongside the adapter. → **Story 3.5**
- **Notification wire DTOs** — port types carry no `serde` (Pattern-0); serialization is the adapter/wire layer's concern. → **Story 3.5 or 3.6**
- **Notifications inbox / "While You Slept" recap** — aggregation of atomic per-recipient notifications is a read-side concern. → **Story 3.6**
- **Lazy-consensus delivery-confirmation consumption** — E8 reads the `DeliveryConfirmed` events; only `Confirmed` satisfies the D9 consent gate. → **Epic 8**
- **Frozen-window suppression gate** — suppresses notifications during frozen windows. → **Epic 11**

## Deferred from: code review of 1-5b-data-driven-notification-contract (2026-06-30)

- `StubNotificationPort` cannot return `Err(NotificationError)` — limits future error-path testing; consistent with `DevStubIdentity`'s always-succeeds pattern, real fault injection is `DeliveryFaultPort` territory. _[crates/application/src/testkit/notification_stub.rs:60]_
- `NotificationBody::fields()` returns `&BTreeMap<String, FieldValue>`, leaking the internal collection type — an iterator-returning accessor would be a compatible follow-up. _[crates/application/src/ports/notification.rs:95]_
- `NotificationKind::new` / `NotificationBody::with_field` accept empty strings/keys with no validation — not spec-required; likely belongs to the producing epic. _[crates/application/src/ports/notification.rs:36,86]_
