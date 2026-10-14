---
baseline_commit: 7b080bb3d2b1147cbe4e2d7b3350e651ad3855d9
---

# Story 3.2: Ephemeral presence — honest decaying states, never in the ledger

Status: review

<!-- ATDD: P0 (sprint-status.yaml). Red-phase acceptance tests MUST exist for all P0 scenarios before implementation (ATDD→Implementation gate). -->

## Story

As a **Member**,
I want **to see who is present and where, with states that decay honestly**,
so that **I have accurate co-presence without ever being misled by a stale cursor — and presence never pollutes the durable record.** *(FR-46, NFR-7)*

## Acceptance Criteria

**AC1 — Honest decaying presence states (region-level chip).**
**Given** `PresencePort` + `PresenceBusPort` and the UNLOGGED presence table (`migrations/0006_presence.sql`; see §Migration-numbering below)
**When** a Member is active then goes silent
**Then** their region-level presence-chip (UX-DR17) shows distinct states — viewing `◎` / active `✎` / away `☾` / stale-gone `◌` (AI-generating `✦` arrives in Epic 5) — decaying **present → away → gone** via a heartbeat ramp, **never drawn as fresh when stale**.

**AC2 — Ephemeral-separation invariant, proven by a STRUCTURAL type wall (not a runtime canary).**
**Given** the ephemeral-separation invariant (D45/D21; NFR-7 counter-metric)
**When** any presence or cursor update occurs
**Then** it **never produces a durable table row or a Provenance DAG entry** — proven **structurally**: `LedgerWriterPort::append` accepts only `DomainEvent`, there is **no presence variant** and **no `From<Presence*> for DomainEvent`** (nor any `serde`-shaped escape hatch), so a leak line **does not compile**. The "ephemeral-leak canary" is a **`trybuild` compile-fail gate**: the mutant (`impl From<PresenceEntry> for DomainEvent { … }`) **must fail to build** — the canary catches itself (satisfies epics.md:308 "caught by the canary itself, not a separate test"). Presence is **snapshot-on-connect, never resumed**.
> **Preflight ruling (2026-07-10, R1):** the lead ruled the leak guarantee **structural, not runtime**. Do NOT build a synthetic runtime leak-mutant — presence structurally cannot reach the ledger, so a hand-rolled runtime mutant would only catch the thing built to be caught (vacuous). The type wall is the P0 gate. A crate-level `cargo tree` guard is **insufficient** (the composition root legitimately holds both `PresencePort` and `LedgerWriterPort`); the guarantee is a **data-flow/type fact** enforced by the `append` signature, not a dependency-graph fact.

**AC3 — Presence-announcement floor (accessibility).**
**Given** the presence-announcement floor (UX-DR31; NFR-6)
**When** presence changes
**Then** only **capability-changing transitions announce** (join/leave debounced-`polite`, conflict `assertive`); cursor/viewing movement is **silent**, and identity **always carries the person's name in text** (never color/position alone).

**AC4 — Structural no-commit for interrupted ephemeral streams (behavioral gate → 5.7).**
**Given** an interrupted ephemeral frame stream (e.g. a presence burst)
**When** the stream is cut mid-stream
**Then** **nothing durable is committed** — proven **structurally here** (ephemeral frames carry no SSE `id:` and have no commit path; folds into AC2's type wall). The **behavioral interrupt gate with a differential positive control** (stream that *does* commit when completed vs *doesn't* when interrupted) is **deferred to Story 5.7**, where `GenerationProduced` provides a real durable counterpart to withhold.
> **Preflight ruling (2026-07-10, R2):** presence has **no durable counterpart**, so "interrupt → no commit" is vacuously true on presence (`assert(true)`). Building a test-only durable-shadow harness just to give this gate something to withhold was rejected as speculative test-scaffold churn (1-8/2-1 lesson). 3.2 owns the structural half only; the falsifiable behavioral gate lives at 5.7.

**AC5 — Honest decay is CLIENT-DRIVEN on stream-silence (added at preflight).**
**Given** a client whose SSE presence stream has gone silent (backgrounded tab, stalled/dropped connection — pairs with 3.1's *"Reconnecting — showing last synced state"* banner)
**When** no presence frame (for anyone) arrives within the heartbeat interval
**Then** every presence-chip **degrades toward `◌` on its own, client-side** — "absence of news is news"; the client **never renders a solid/fresh chip from a stale snapshot** (the exact stale-as-fresh lie AC1 forbids). Decay is computed by the **same pure `presence_state(age)` function** the server uses (see Dev Notes → *Decay lives in `wire`*), so server and client can never disagree on what "away" means.
> **Preflight ruling (2026-07-10, R3, Sally):** server-clock-only decay renders stale-as-fresh in a stalled browser — the server knows the member is gone, but the *client* holds a confident old snapshot and a server-side gate can't see the lie. Honest decay MUST run client-side on stream-silence. **The behavior ships in 3.2**; its automated `wasm-bindgen-test` **gate is an explicit IOU** deferred to the headless-browser test-infra story (Epic-1 carryover, same deferral 3.1 made for its Tier-2 tests) — deferred **openly**, not silently.

---

## Tasks / Subtasks

> **Sequencing rule (ATDD P0):** Task 1 (red-phase scaffolds) is written **first** and must RED before any implementation. Do not lift bodies into impl crates until green. Do not claim "passing" without attached machine-verified output (Epic-2 honesty rule).

- [x] **Task 1 — Red-phase ATDD scaffolds FIRST (AC1–AC5).** *(P0 gate: failing acceptance tests exist for all scenarios before impl.)*
  - [x] `crates/server/tests/presence_atdd_red.rs` with `#![cfg(feature = "atdd_red")]` — one `#[test]`/`#[tokio::test]` per AC scenario, modeled on `crates/server/tests/realtime_transport_atdd_red.rs`. Confirm `atdd_red = []` in `crates/server/Cargo.toml` (already present). *(The AC5 client-decay proof is a `wasm-bindgen-test` deferred on infra — see Task 9; the server-side pieces of AC1–AC4 are ATDD-red here.)*
  - [x] Verify feature-OFF compiles to an empty binary (`cargo test -p server` green); feature-ON is RED (`cargo test -p server --features atdd_red`).
  - [x] Scenarios: (a) `wire::presence_state(age)` maps active→silent through ◎/✎→☾→◌ and never returns a fresh state past the stale threshold (pure unit test, `wire`); (b) **structural** — the `trybuild` mutant `From<PresenceEntry> for DomainEvent` does not compile / presence never reaches `append` (Task 7); (c) snapshot-on-connect returns current presence, never a resume replay, and presence never advances `Last-Event-ID`; (d) capability-changing transition announces, cursor/viewing does not; (e) an interrupted ephemeral stream has no commit path (structural; behavioral → 5.7).

- [x] **Task 2 — Define the ports (AC1, AC2).** In `crates/application/src/ports/presence.rs`:
  - [x] `PresencePort` — the ephemeral presence store. `#[async_trait] pub trait PresencePort: Send + Sync` (async: it touches the UNLOGGED table / in-memory store). Methods for: upsert-heartbeat (actor, region, state, heartbeat timestamp minted at the edge from `ClockPort`), snapshot-current (region → live presence list; **decay is applied by the pure `wire::presence_state(age)` helper**, not baked into the store), and expire/decay-sweep. Plain-data param/return structs (`PresenceEntry`, `PresenceSnapshot`), no `serde` in the port (Pattern-0; serialization is the wire/adapter concern).
  - [x] `PresenceBusPort` — the broadcast seam (D21). **NOT a dead stub — ship `LocalPresenceBus` as the v1 implementation ON THE LIVE PATH** (it delegates to `SseHub::publish`), so production presence traffic flows through the seam from day one and Epic 8 swaps in `PgFanoutPresenceBus` at a single call site. A `sync` trait is acceptable if it carries no I/O (see `ports/delivery_fault.rs`). *(Preflight R-Bus: a seam with zero callers is a fossil that rots — Dana/Amelia. Put single-node broadcast through the port or don't define it.)*
  - [x] `enum PresenceError` with hand-written `Display` + `impl std::error::Error` (match `change_feed.rs`/`delivery_fault.rs` error style).
  - [x] Register in `crates/application/src/ports/mod.rs` (`pub mod presence;` + alphabetical `pub use` re-exports).
  - [x] **Guardrail (the P0 type wall, AC2):** `PresencePort` exposes **no** method returning/accepting a `DomainEvent`, and `PresenceEntry`/`PresenceSnapshot` are structurally incapable of becoming a `DomainEvent` (no `From`, no variant). Signature discipline IS the ephemeral-separation gate — see Task 7.

- [x] **Task 3 — Scripted test-double + default impl (AC1, AC2).**
  - [x] `crates/application/src/testkit/presence_stub.rs`: `ScriptedPresence` (in-memory `HashMap`/`VecDeque`, `AtomicUsize` call counters), modeled on `ScriptedChangeFeed`/`ScriptedDeliveryFaultPort`. Register in `testkit/mod.rs`.
  - [x] Default single-node production impl in `crates/application/src/services/presence.rs` — holds the in-memory presence store and the **sweep** (walk entries, compute age at the edge via `ClockPort`, call the pure `wire::presence_state(age)` helper). The store/sweep is the *stateful edge* concern; the *decay law* is the pure helper in `wire` (Task 4). Register in `services/mod.rs`. (Real Pg-UNLOGGED adapter is Task 5.)

- [x] **Task 4 — The decay LAW is a pure function in `wire` (AC1, AC5).** *(Preflight R-Decay: it must run BOTH server-side and in the WASM client — `web` on `wasm32` links neither `application` nor `adapters`, so the shared decay function cannot live there; it goes in `wire` next to the enum it returns. Winston: "purity that both sides share belongs in the shared pure crate.")*
  - [x] Add `pub fn presence_state(age: core::time::Duration) -> PresenceStateWire` in `crates/wire/src/lib.rs`, immediately beside `PresenceStateWire`. **Takes a `Duration`, not a `ClockPort`** — the *caller* (server sweep or client tick) computes age; the function is pure, total, `no_std`-friendly, and identical on both sides so server and client can never disagree on "away."
  - [x] Thresholds from EXPERIENCE.md §Presence honesty & decay: **present** (≲10s) → **away** (30–60s, or tab hidden) → **gone** (>~2min). Map → `PresenceStateWire` { `Viewing`, `Active`, `Away`, `StaleGone` } (`AiGenerating` reserved, Epic 5). Stale carries "last active N ago" and MUST render dashed/`◌`, never solid/fresh.
  - [x] Unit-test the pure function directly (table of `age → state`); no clock, no async, no adapter. Both the server sweep (Task 3) and the client chip (Task 9) call this one function.

- [x] **Task 5 — UNLOGGED presence store + migration (AC2).**
  - [x] `migrations/0006_presence.sql` — an **`UNLOGGED`** table named **`member_presence`** (never WAL-logged, truncated on crash — correct for ephemeral data), explicitly outside the durable event store, **never hash-chained**. Columns: actor id/kind, region id, presence state, `last_heartbeat_at`. Include the D45/D21 rationale as a SQL comment. **This migration creates ONLY `member_presence`.** *(Preflight R-Migration, Amelia's catch: `sqlx` migrations are content-hashed and IMMUTABLE once shipped — editing `0006` after it lands is a hard error in every environment that ran it. So D53 dependency-health presence CANNOT "share" this file; it gets its **own** future migration at the next-free number when it lands. The test-design "health is presence, migration 0011" note meant the same **storage class / architectural bucket**, not one physical file.)*
  - [x] `crates/adapters/src/presence/` (or `adapters/src/pg/presence.rs`) — `PgPresence: PresencePort` (adapters drop `Port`, prefix concrete tech — Pattern 6). ssr-only, feature-gated. Register in `crates/adapters/src/lib.rs`.
  - [x] Pg integration tests `#[ignore]` (Docker/testcontainers), mirror `crates/adapters/tests/pg_ledger.rs` / `changefeed.rs`. Docker was unavailable in 3.1 CI — compile them, expect runtime-skip locally.

- [x] **Task 6 — Broadcast + snapshot-on-connect (AC2).** In `crates/server/src/sse/mod.rs`:
  - [x] Presence rides the EXISTING ephemeral path: `hub.publish(SseFrame::Ephemeral(EphemeralFrame::Presence(PresenceWire{..})))`. `SseHub::publish` already broadcasts ephemeral payloads directly (no doorbell) and `encode_frame` already emits `id: None` for ephemeral. **Do not add presence to `replay_frames` / the `Last-Event-ID` cursor path.**
  - [x] Add **snapshot-on-connect** in `sse::subscribe` (near `mod.rs:222-244`): on new subscription, read the current presence snapshot (via `PresencePort`) and emit it as ephemeral frames — a fresh read at subscribe time, **never a resume replay**.
  - [x] Add `PresencePort` (+ `PresenceBusPort` stub) to `SseState` (`sse/mod.rs:79-145`).
  - [x] Client→server heartbeat: a small fire-and-forget **POST** presence route (D45 "POST up"), added in `crates/server/src/lib.rs` alongside `/api/events`. Presence POSTs are fire-and-forget (no expected-version/idempotency — they are not commands).

- [x] **Task 7 — Ephemeral-leak canary = STRUCTURAL type-wall gate (AC2). P0.** *(Preflight R1: structural, not runtime. The guarantee is a type/data-flow fact, NOT a crate-dep fact — the composition root legitimately holds both `PresencePort` and `LedgerWriterPort`, so a `cargo tree` guard can't express it.)*
  - [x] **`trybuild` compile-fail test** (e.g. `crates/application/tests/ephemeral_leak_wall/` with a `.rs` fixture + `.stderr`): the mutant `impl From<PresenceEntry> for DomainEvent { … }` (and/or `ledger.append(presence_entry)`) **must FAIL to compile**. The test asserts the build error — the mutant *is* the canary catching itself (satisfies epics.md:308: caught by the canary itself, not a separate runtime test).
  - [x] Verify the property is load-bearing: confirm `LedgerWriterPort::append` accepts only `DomainEvent`, `DomainEvent` has no presence variant (8 variants, exhaustive), and no `From<Presence*>`/`serde` path exists. The gate reds if a future change loosens `append` or adds such a conversion.
  - [x] Register in `xtask/src/gates/mod.rs`: new `GateId::EphemeralLeakCanary` variant (macro `:33` + exhaustiveness witness `:40`) + one `REGISTRY` `GateEntry` (`epic: 3`, `kind: Port`, `status: Implemented`, `SuiteRequirement::Suite(Some(MutationEvidence { two_pole_test: "<the trybuild test name>" }))`). If the discoverability scanner only walks `TWO_POLE_TEST_SEARCH_PATHS`, place/point the gate so the compile-fail artifact is discoverable, or add a thin default-on wrapper test asserting the `trybuild` harness ran.
  - [x] **Do NOT bump `COMPLETED_THROUGH_EPIC`** (stays `2`). **Do NOT** build a synthetic runtime leak-mutant adapter — that catches only what it was built to catch (vacuous).

- [x] **Task 8 — Structural no-commit for interrupted ephemeral streams (AC4).** *(Preflight R2: the behavioral gate is vacuous on presence — no durable counterpart to withhold — so it moves to 5.7.)*
  - [x] Prove the **structural** half here (folds into Task 7's wall + the existing 3.1 transport facts): ephemeral frames carry no SSE `id:` (`encode_frame` → `id: None`), `SseHub::publish` only rings a doorbell for *durable* frames, and there is no commit path from an `EphemeralFrame`. A default-on test asserting these structural facts is sufficient for 3.2.
  - [x] **DEFER** the behavioral interrupt gate (differential positive control: a stream that *commits when completed* vs *doesn't* when interrupted*) to **Story 5.7**, where `GenerationProduced` supplies a real durable counterpart. Record this deferral in `deferred-work.md` and in the Story 5.7 references. **Do NOT** build a test-only durable-shadow harness in 3.2 just to manufacture a positive control (speculative scaffold churn — 1-8/2-1 lesson).
  - [x] Optionally register `GateId::EphemeralFrameNoCommit` (`epic: 3`, `kind: Port`, `Implemented`) for the structural fact, with a note that the behavioral `mid-token-no-commit` binding lands at 5.7.

- [x] **Task 9 — Presence-chip UI + announcement floor + client-side decay (AC1, AC3, AC5).** In `crates/web/`:
  - [x] Presence-chip component (`crates/web/src/components/`) rendering UX-DR17: WHO = identity-hue on the **avatar/monogram only**; WHAT = hueless glyph + label. Glyphs `◎`/`✎`/`☾`/`◌` (`✦` reserved). Decay opacity ramp present `1.0` → away `0.6` → stale-gone `0.35`; stale = dashed border + `◌` + "last active …" (never a solid present chip). Identity always carries the name in text. `shell.rs:698` already imports `PresenceWire`/`PresenceStateWire` in its test module.
  - [x] **Client-side decay on stream-silence (AC5).** The chip must **not** trust its last snapshot indefinitely. On a client tick, recompute each chip's state via `wire::presence_state(age)` (Task 4) using the age since that member's last received heartbeat; when **no** presence frame has arrived within the heartbeat interval (stalled/backgrounded/dropped stream), every chip degrades toward `◌` on its own — "absence of news is news." Wire this to 3.1's reconnect state (the *"Reconnecting — showing last synced state"* banner): when the stream is known-stale, the presence rail reads uncertain, never confident-fresh. *(Preflight R3, Sally — this is the AC1 stale-as-fresh lie a server-only gate can't catch.)*
  - [x] **Announcement floor (AC3):** ARIA live region — **capability-changing transitions only**: join/leave `aria-live="polite"` (debounced), conflict `assertive`; cursor/viewing changes **silent** (decorative, D21). Bind tests to the `data-state`/`data-testid` enum, NOT the copy (copy is UX-owned; test-design firewall).
  - [x] Colors from DESIGN.md tokens only — no raw hex (the `A11yShellKeyflow` gate scans for raw hex). Presence uses `{colors.presence}` violet, off the semantic/trust axis.
  - [x] **Test gate = honest IOU.** The automated proof of client-decay-on-silence is a `wasm-bindgen-test` (headless browser); that infra is **not yet built** (Epic-1 carryover, same wall 3.1 hit). Ship the behavior in 3.2; **defer the automated gate** to the headless-browser test-infra story and record the IOU in `deferred-work.md` — deferred openly, not silently.

- [x] **Task 10 — Compose + verify.**
  - [x] Wire the presence adapter/bus + default service in `crates/server/src/main.rs` (production root) and `crates/web/src/app_state.rs` (`AppState` gains presence port(s); `OnceLock` singleton pattern).
  - [x] Lift green ATDD bodies into permanent `#[cfg(test)]`/integration homes; delete the `_atdd_red.rs` scaffold + feature usage once green (per the red-phase convention).
  - [x] Run and attach output: `cargo build --workspace`, `cargo clippy --workspace -- -D warnings`, `cargo test --workspace`, `cargo fmt --check`, `cargo xtask verify`.

---

## Dev Notes

### ⚑ Preflight resolutions (Code-Review-Crew, 2026-07-10) — read these first
The preflight (Winston/Amelia/Murat/Dana/Sally) reshaped six things for long-term correctness. They are baked into the ACs/Tasks above; summarized here so nothing is missed:
1. **Decay law lives in `wire`, not `application`/`domain`.** One pure `presence_state(age: Duration) -> PresenceStateWire`, called by *both* server sweep and WASM client — so they can never disagree. (Forced by AC5; `web` on wasm32 can't link `application`.)
2. **Ephemeral-leak canary = STRUCTURAL type wall, not a runtime canary.** `LedgerWriterPort::append` takes only `DomainEvent`; a `trybuild` compile-fail mutant (`From<Presence*> for DomainEvent`) must not build. No synthetic runtime leak-mutant.
3. **AC4 honestly scoped:** structural no-commit here; the behavioral interrupt gate (with a positive control) → **Story 5.7** (presence has no durable counterpart to withhold, so the behavioral gate is vacuous here).
4. **`PresenceBusPort` ships as `LocalPresenceBus` on the LIVE path** (delegates to the hub) — not a dead uncalled stub. `PgFanout` deferred to Epic 8.
5. **Migration creates ONLY `member_presence`.** The "D53 shares migration 0006" idea is mechanically impossible (sqlx migrations are content-hashed/immutable once shipped); D53 health-presence gets its own future migration.
6. **New AC5:** honest decay is **client-driven on stream-silence** (behavior ships; `wasm-bindgen-test` gate is an honest IOU to the test-infra story).

### What this story IS (and is not)
- **IS:** the ephemeral presence substrate — the ports (`PresencePort`; `PresenceBusPort` via `LocalPresenceBus` on the live path), the UNLOGGED `member_presence` store, the pure decay law in `wire`, the server sweep, snapshot-on-connect, the presence-chip UI + ARIA floor + client-side decay-on-silence, and **two P0 STRUCTURAL gates** (ephemeral-leak type wall + interrupted-ephemeral structural no-commit).
- **IS NOT:** optimistic concurrency / reconciliation card / soft-lock behavior (**Story 3.3** — though the `active ✎`/"X is editing here" presence state feeds 3.3's soft-lock, D46), delivery receipts / `NotificationPort` FSM (**Story 3.5** — durable, judgment-bearing, the opposite of presence), the notifications inbox (**Story 3.6**), pixel-level live cursors (**v1.1**), multi-node presence fan-out (**deferred**, D21), and the generation-specific `mid-token-no-commit` (**Story 5.7**).

### The load-bearing invariant (AC2) — presence is NEVER a fact
- **`architecture.md:323` (D45) / `:295` (D21) / `:97` (D16) / `:81` (D8):** ephemeral presence/cursor data **NEVER enters a durable table or the Provenance DAG** — zero judgment weight. The system may *lose* certainty but never *manufacture* it; the human-judgment weight of presence, elapsed time, and silence is exactly **0**.
- **Presence is NOT a `DomainEvent`.** `crates/domain/src/lib.rs::DomainEvent` has 8 variants, exhaustively matched with **no `_` wildcard** at every projection/anchoring/translation site. **Do not add a presence variant** — that IS the leak the canary guards. There is no `decide`/`evolve`, no aggregate, no hash-chain for presence.
- **Structurally already enforced (3.1):** `encode_frame` gives ephemeral frames `id: None`; `SseHub::publish` broadcasts ephemeral payloads but only *rings a doorbell* for durable ones; `replay_frames` reads only durable events. 3.2 must **preserve** this — presence is snapshot-on-connect (separate read at subscribe), never in `replay_frames` / `Last-Event-ID`.

### Presence vs Delivery Receipt — the two must NEVER be conflated
- **`architecture.md:606` "presence ≠ delivery".** Delivery Receipts (D9/D55, Story 3.5) ARE durable ledger facts (they gate lazy consensus). Presence (D45/D21) is NOT durable (zero weight). Same word "online" must never stand in for "delivered/seen". EXPERIENCE.md:205: "The UI never conflates 'online' with 'saw it'." Keep the two in separate columns (Story 3.6 UX-DR24).

### Reuse — the SSE ephemeral path already exists (do NOT recreate)
- **Wire types EXIST** in `crates/wire/src/lib.rs` (from Story 1.5, adapter-free, kernel-only dep):
  - `SseFrame` (`:373`, `#[serde(tag="frame_type")]`) → `Durable(DurableFrame)` / `Ephemeral(EphemeralFrame)`.
  - `EphemeralFrame` (`:408`, `#[serde(tag="ephemeral_kind")]`, derives `PartialEq,Eq`) → `Presence(PresenceWire)` / `GenerationToken(..)` / `ConflictNotice(..)`.
  - `PresenceWire` (`:422`): `{ actor: ActorWire, state: PresenceStateWire, region_id: Option<String> }`.
  - `PresenceStateWire` (`:345`, `snake_case`): `Viewing, Active, AiGenerating, Away, StaleGone`.
  - `DurableFrame { cursor: u64, event: RecordedEventWire }` (`:391`) sets `id:`; ephemeral never does.
  - Golden round-trip: `crates/wire/tests/envelope_round_trip.rs` already round-trips `EphemeralFrame::Presence` (`:299-311`). Extend only if you change presence wire fields.
- **Server hub EXISTS** (`crates/server/src/sse/mod.rs`): `SseSignal::Ephemeral(EphemeralFrame)`, `SseHub::publish` (ephemeral → direct broadcast; durable → doorbell), subscriber loop encodes ephemeral with no `id:`. Presence works today via `hub.publish(SseFrame::Ephemeral(EphemeralFrame::Presence(..)))`. **Missing = the producer** (heartbeat/decay), the `PresencePort` seam, snapshot-on-connect, and the UNLOGGED store.

### Migration numbering — RESOLVED: `0006` (sequential)
- **Decision (lead, 2026-07-10):** use **`0006_presence.sql`** — repo convention is strictly sequential-next-free (`CONVENTIONS.md:36`); repo is at `0005_realtime_changefeed.sql`. AR-9's `0011_presence` is an **architectural label, not a filename** (the repo already diverged: AR-9 reserves `0005` for `notify`, the repo took it for `realtime_changefeed`). Record the reconciliation in a SQL comment referencing AR-9's `0011` intent. See project memory *migration-numbering-labels-vs-sequential* — the same reconciliation recurs for 3.4/3.5/Epic-4.
- **Preflight catch (R-Migration):** the table is `member_presence` and this migration creates **only** it. `sqlx` migrations are content-hashed and immutable once shipped, so a later story (D53 health-presence) **cannot** edit/extend `0006` — it needs its own migration. Do not reserve space for it here.

### Anti-vacuous discipline (D32) — why both P0 gates are STRUCTURAL
- **`architecture.md:238-243` (D32):** "same suite against real+mock" is **vacuous by default**. Every gate MUST have a mutant that turns it RED, or it's vacuous and FAILS.
- **Preflight ruling:** presence structurally *cannot* reach the ledger, so a **runtime** leak-canary would only catch a hand-rolled mutant built to be caught — the 2-4 "participation trophy" failure. Both P0 gates are therefore **structural**: (1) the **type wall** — a `trybuild` compile-fail mutant (`From<Presence*> for DomainEvent`) that must not build (Task 7); (2) the **structural no-commit** facts for interrupted ephemeral streams (Task 8). The behavioral interrupt gate with a differential positive control needs a durable counterpart to withhold → deferred to **Story 5.7** (generation), not faked here.
- **Epic-2 recurrence warning:** 2.4/2.5 shipped tautological assertions. Do NOT write a gate that asserts the happy path only, and do NOT build a durable-shadow harness just to manufacture a positive control (speculative churn, 1-8/2-1 lesson).
- **Stateful-port rule (`architecture.md:369`):** if `PresencePort` gets a real Pg adapter, it needs **three adapters** — narrowed mock + real-testcontainers + a fault/cassette adapter — with a conformance suite (`crates/application/src/testkit/conformance/`).

### `PresenceBusPort` — a LIVE seam, not a dead stub (D21)
- v1 presence is single-node; multi-node fan-out is **deferred** (`architecture.md:186`, epics.md:298). **But born as a stub trait with zero callers is a fossil that rots (preflight R-Bus).** Ship **`LocalPresenceBus`** as the v1 impl that delegates to `SseHub::publish`, and route the single-node broadcast **through the port** — so production traffic exercises the seam on day one and Epic 8 swaps `PgFanoutPresenceBus` at one call site. Do not build LISTEN/NOTIFY presence fan-out now.

### Determinism / clippy
- Presence **adapters** live in `crates/adapters/` (the imperative shell) — they MAY use `std::time`, net, etc. The `domain`-crate deny-set (`clippy.toml`: time/rand/fs/net/float/unwrap/panic; `serde_json` banned in `domain`) does **not** bind adapters. Mint heartbeat timestamps at the edge via **`ClockPort`** (D3) for testability; the **pure decay law** (`wire::presence_state(age)`) takes a `Duration` and holds no clock. Presence is **off the replay path**, so the replay panic-adapter (D29) does not apply.

### Accessibility specifics (AC3) — authority = EXPERIENCE.md / DESIGN.md
- **EXPERIENCE.md:165 (presence-announcement floor):** announce only capability-changing transitions — join/leave `polite` (debounced), conflict `assertive`; cursor/viewing **silent** (decorative, D21). Identity always carries a text label (name) — never color/position alone.
- **EXPERIENCE.md:159:** presence is announced as decorative/ephemeral, explicitly NOT judgment-bearing.
- **DESIGN.md:373-378 (`presence-chip`):** glyphs `◎`/`✎`/`✦`/`☾`/`◌`; opacity ramp `1.0`/`0.6`/`0.35`; stale = `dashed border + ◌ + "last active …"`, never a solid present chip. WHO hue only on the avatar/monogram.
- Tests bind to `data-state`/`data-testid` enums, **not copy** (Winston's firewall). Assert `aria-live` politeness as its own attribute per surface (test-design-decisions §Testability).

### Project Structure Notes
- **Decay law (pure)** → `crates/wire/src/lib.rs` — `presence_state(age: Duration) -> PresenceStateWire`, beside the enum. Shared by server + WASM client (the reason it's in `wire`, not `application`).
- **Ports** → `crates/application/src/ports/presence.rs` (+ register `ports/mod.rs`). No `domain` presence code.
- **Test-double** → `crates/application/src/testkit/presence_stub.rs`; **default service (store + sweep)** → `crates/application/src/services/presence.rs`; **`LocalPresenceBus`** (live-path bus impl) → `crates/application/src/services/` (register `services/mod.rs`).
- **Wire** → presence DTOs already in `crates/wire/src/lib.rs` (reuse; extend tests only if fields change) + the new `presence_state` fn.
- **Adapter** → `crates/adapters/src/presence/` (or `pg/presence.rs`), ssr-only, feature-gated (register `adapters/src/lib.rs`).
- **Server** → `crates/server/src/sse/mod.rs` (snapshot-on-connect + `SseState` port + broadcast via `LocalPresenceBus`), `crates/server/src/lib.rs` (POST heartbeat route), `crates/server/src/main.rs` (wiring).
- **Web** → `crates/web/src/components/` (presence-chip + client-side decay tick), `crates/web/src/app_state.rs` (`AppState` gains port).
- **Migration** → `migrations/0006_presence.sql` — UNLOGGED `member_presence` only.
- **Gates** → `crates/application/tests/` (`trybuild` compile-fail wall) + `xtask/src/gates/mod.rs` (`GateId::EphemeralLeakCanary`, `EphemeralFrameNoCommit`).
- Dependency rule (`architecture.md:571`): `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`; `web = kernel + wire (+ application under ssr)`. Adapters see `ports`, never `domain`. WASM `web` links neither `adapters` nor `application` — keep presence adapter ssr-only (Guard A/B).

### References
- [Source: epics.md#Story-3.2] (lines 713–735) — the four epic AC clusters (this story splits AC4 and adds AC5 per the 2026-07-10 preflight).
- [Source: Code-Review-Crew preflight, 2026-07-10] — six resolutions banked in Dev Notes ⚑ (decay-in-`wire`, structural type-wall canary, AC4→5.7, `LocalPresenceBus` live path, `member_presence`-only migration, AC5 client-decay).
- [Source: architecture.md:323 (D45)] — SSE envelope union, ephemeral-separation invariant, the three D45 ports, snapshot-on-connect, the five `realtime_truth_harness` gates.
- [Source: architecture.md:295 (D21)] — presence outside the ledger behind `PresenceBusPort`, multi-node deferred.
- [Source: architecture.md:97 (D16) / :81 (D8)] — epistemic conservation; presence = zero judgment weight.
- [Source: architecture.md:238-243 (D32)] — anti-vacuous conformance; mutate-the-suite meta-gate.
- [Source: architecture.md:516 / :710] — UNLOGGED presence table, outside durable store, never hash-chained (AR-9 labels it `0011`; repo file is `0006_presence.sql`).
- [Source: architecture.md:528-530 / :603] — `wire` SSE envelope union; FR-46/NFR-7 structure mapping.
- [Source: architecture.md:575 / :651 / :676 (NFR-6)] — ARIA live regions for presence.
- [Source: architecture.md:317 (D42) / :323] — `GenerationToken` ephemeral / `mid-token-no-commit` (generic here, generation-specific → 5.7).
- [Source: architecture.md:325 (D46)] — presence soft-lock is advisory ephemeral (feeds Story 3.3).
- [Source: test-design-decisions-2026-06-22.md #B5→D53] — health probe is presence (UNLOGGED, mig 0011), never a ledger event; shares 0011 with member presence.
- [Source: EXPERIENCE.md:159,165,205,210-239] — presence & co-presence, honesty & decay ramp, announcement floor, presence≠delivery.
- [Source: DESIGN.md:355-378,428,430] — `presence-chip` component, WHO⟂WHAT, decay opacity, presence-off-semantic-axis.
- [Source: CONVENTIONS.md:36] — migration sequential-numbering rule (→ `0006`).
- [Source: sprint-status.yaml:182] — 3.2 is ATDD **P0** (red-phase mandatory).

## Previous Story Intelligence (3.1 — SSE transport)

- **The ephemeral rail is built.** `SseSignal::Ephemeral`, `SseHub::publish` (ephemeral broadcast vs durable doorbell), `encode_frame` (`id: None` for ephemeral), `replay_frames` (durable-only). 3.2 layers the presence producer + store on top and must not touch the durable cursor path.
- **Stale `Last-Event-ID`** → `ReplayGapError::InvalidBounds` → `204 NO_CONTENT` (terminal). Presence must not interact with this path.
- **`DeliveryFaultPort` was born as a shared seam (PR-6)** — the exact template for how `PresenceBusPort` is born (trait + scripted double now, real fan-out deferred).
- **`PresenceWire.region_id: Option<String>` exists** — presence is region-level (UX-DR17). The `region_routing` always-allow stub (3.3, epics.md:757) is a **distinct** concept from presence regions.
- **Exhaustive `DomainEvent` matches, no `_` wildcard** (Epic-2 discipline) — resist any temptation to route presence through the ledger/translation path.
- **Honesty rule (Epic-2 retro / action item):** no "passed on first attempt" claim without attached verification-command output; clippy/fmt machine-verified before review.

## Git Intelligence Summary

- `7b080bb` **3-1** real-time projection transport (SSE down / POST up / Last-Event-ID resume) — the substrate 3.2 extends; built `last_event_id_gap_free`, `convergence-under-loss`, `NOTIFY-missed-recovery` gates. 3.2 owns the remaining two: **ephemeral-leak canary** + **generic ephemeral-frame-interrupt** (mid-stream-no-commit).
- `40d94da` epic-2 retro + epic-3 critical-path prep — the exhaustive-match conversion, checked-arithmetic/anti-vacuous meta-gate prep.
- Branch: `epic-3`. Migrations currently `0001–0005`; next-free `0006`.

## Latest Tech Information

- **Postgres `UNLOGGED` table** — not WAL-logged, not crash-safe, truncated on crash/restart; the correct storage class for ephemeral presence (D45). Never hash-chained, never in `sqlx` migration scope for durable data (D20: migrations manage only `events` + checkpoints; presence is additive/outside).
- **`sqlx 0.9`** migrations (D20). Raw SQL, `NNNN_name.sql`. Mirror `0005_realtime_changefeed.sql` for the trigger/`pg_notify` idiom (presence is single-node v1 — no NOTIFY fan-out).
- **`async-trait`** is the agreed dyn-dispatch mechanism for async ports (`architecture.md:205,236`). Use it for `PresencePort` (I/O). A sync trait (no `async_trait`) is fine for `PresenceBusPort` if it carries no I/O (see `ports/delivery_fault.rs`).
- Inherit workspace-pinned versions (`Cargo.toml [workspace.dependencies]`); do not introduce new pins.

## Project Context Reference

- No `project-context.md` present in-repo (persistent-facts glob empty). Governing context = `architecture.md` (D-decisions), `epics.md` (Epic 3), the UX spines (`DESIGN.md`/`EXPERIENCE.md`), `test-design-decisions-2026-06-22.md` (D49–D55), `CONVENTIONS.md`, and the Epic-2 retro action items.
- **Binding meta-gates carried into Epic 3:** anti-vacuous mutation gate (no tautological assertions), checked-arithmetic (N/A here — no Decimal), exhaustive-match discipline, Dev-Agent-Record honesty rule, preflight Code-Review-Crew standard practice.

## Dev Agent Record

### Agent Model Used

openai-codex/gpt-5.6-sol

### Debug Log References
- 2026-07-11: `cargo test -p ideapot-server` — 21 passed (feature off).
- 2026-07-11: `cargo test -p ideapot-server --features atdd_red` — expected RED; unresolved presence port, decay law, SSE snapshot/no-commit helper, and presence-chip contracts.
- 2026-07-11: `cargo check -p ideapot-web --features web --target wasm32-unknown-unknown` — passed.
- 2026-07-11: `cargo build --workspace` — passed.
- 2026-07-11: `cargo clippy --workspace -- -D warnings` — passed.
- 2026-07-11: `cargo test --workspace` — 337 passed across 80 suites; 15 configured tests ignored.
- 2026-07-11: `cargo fmt --check` — passed with no output.
- 2026-07-11: `cargo xtask verify` — all guards and positive controls passed.
 
### Implementation Plan

Implement in story order: define the plain-data presence ports and scripted/default stores; add the shared pure decay law; add the UNLOGGED PostgreSQL adapter; route snapshot, heartbeat, and live broadcast through the existing ephemeral SSE rail; enforce the ledger wall with `trybuild`; add structural no-commit coverage and explicit deferrals; build the token-driven accessible web chip with client-side decay; compose production state; then promote the ATDD contracts and run all required workspace gates.

### Completion Notes List
- Task 1: Added five feature-gated P0 ATDD scenarios; feature-off passed and feature-on failed on the intended missing contracts.
- Task 2: Added plain-data async presence storage and synchronous broadcast ports, handwritten errors, alphabetical exports, and a callback-backed `LocalPresenceBus`; application tests passed (82 tests including the focused bus contract).
- Task 3: Added the countered/error-scriptable in-memory test double and default in-memory store; the sweep derives age from `ClockPort` and delegates state classification to the shared wire law. All 84 application tests passed.
- Task 4: Added the total shared decay law with explicit 0/30/120-second boundaries and monotonic stale behavior; both focused wire tests passed.
- Task 5: Added immutable migration `0006_presence.sql`, feature-gated `PgPresence`, and two ignored Docker integration scenarios. The integration binary compiled; default execution reported both scenarios ignored as configured.
- Task 6: Added authenticated fire-and-forget `/api/presence`, live `PresenceBusPort` broadcast, fresh snapshot-on-connect, shared server decay, and non-resumable identity-bearing presence frames. All 24 server tests passed, including three new presence transport tests.
- Task 7: Added a load-bearing `trybuild` conversion attempt that fails unless `PresenceEntry: Into<DomainEvent>` is introduced; confirmed the eight-variant union has no presence case and ledger append requires `EventWithMeta` wrapping a recorded domain event. Registered the discoverable Epic-3 gate without changing the epic watermark. The focused gate and all 29 xtask tests passed.
- Task 8: Added the differential structural no-commit test (ephemeral negative pole, durable cursor positive control), registered `EphemeralFrameNoCommit`, and recorded the behavioral generation gate against Story 5.7. The focused server test and all 29 xtask tests passed.
- Task 9: Added the token-only identity-bearing presence chip/rail, shared-law browser decay on a one-second tick, reconnect uncertainty floor, coalesced polite join/leave announcements, assertive conflict announcements, and silent cursor movement. Seven web tests passed and `wasm32-unknown-unknown` web-feature checking passed; the requested headless browser gate is recorded as an explicit infrastructure IOU.
- Task 10: Composed `PgPresence`, production `SystemClock`, and live `LocalPresenceBus` into `SseState` and the `OnceLock` web `AppState`, promoted every ATDD body to permanent focused tests, removed the Story-3.2 red scaffold, and passed the complete required verification sequence.

### Change Log

- 2026-07-11: Implemented Story 3.2 ephemeral presence end to end: shared honest decay law, ports/stores/PostgreSQL migration, live SSE snapshot/heartbeat rail, structural ledger/no-commit gates, accessible client-decaying UI, production composition, and focused regression coverage.

### File List
- `_bmad-output/implementation-artifacts/3-2-ephemeral-presence-honest-decaying-states-never-in-the-ledger.md`
- `_bmad-output/implementation-artifacts/sprint-status.yaml`
- `crates/application/src/ports/mod.rs`
- `crates/application/src/ports/presence.rs`
- `crates/application/src/services/mod.rs`
- `crates/application/src/services/presence.rs`
- `crates/application/src/testkit/mod.rs`
- `crates/application/src/testkit/presence_stub.rs`
- `crates/application/tests/presence_service.rs`
- `crates/wire/src/lib.rs`
- `crates/wire/tests/presence_decay.rs`
- `crates/application/tests/presence_bus.rs`
- `crates/adapters/Cargo.toml`
- `crates/adapters/src/lib.rs`
- `crates/adapters/src/determinism.rs`
- `crates/adapters/src/presence/mod.rs`
- `crates/adapters/tests/pg_presence.rs`
- `crates/adapters/tests/system_clock.rs`
- `migrations/0006_presence.sql`
- `crates/server/tests/presence_atdd_red.rs` (deleted after ATDD promotion)
- `crates/server/Cargo.toml`
- `crates/server/src/lib.rs`
- `crates/server/src/sse/mod.rs`
- `crates/server/src/sse/tests.rs`
- `crates/server/src/main.rs`
- `crates/server/src/realtime_truth.rs`
- `crates/web/src/components/shell.rs`
- `crates/web/src/app_state.rs`
- `crates/wire/tests/envelope_round_trip.rs`
- `Cargo.toml`
- `Cargo.lock`
- `crates/application/Cargo.toml`
- `crates/application/tests/ephemeral_leak_wall.rs`
- `crates/application/tests/ephemeral_leak_wall/presence_into_domain_event.rs`
- `crates/application/tests/ephemeral_leak_wall/presence_into_domain_event.stderr`
- `xtask/src/gates/mod.rs`
- `_bmad-output/implementation-artifacts/deferred-work.md`
- `_bmad-output/planning-artifacts/epics.md`
- `crates/web/src/components/mod.rs`
- `crates/web/src/components/presence_chip.rs`
- `crates/web/tests/presence_chip.rs`

---

## Story Completion Status

Implementation and enhanced definition-of-done validation completed. Status: **review**.

**Preflight forks — all RESOLVED (2026-07-10):**
1. **Migration number** → `0006_presence.sql`, sequential (lead-ruled). ✅
2. **Ephemeral-leak canary** → structural `trybuild` type wall, not a runtime canary (lead-ruled structural). ✅
3. **AC4 interrupt gate** → structural here; behavioral gate → Story 5.7 (lead-ruled). ✅
4. **Client-side decay on stream-silence** → new AC5, behavior ships in 3.2, `wasm-bindgen-test` gate deferred to test-infra story (lead-ruled full). ✅
5. **`PresenceBusPort`** → `LocalPresenceBus` on the live path, not a dead stub (crew). ✅
6. **Migration coupling** → `member_presence` only; D53 gets its own migration (crew catch — sqlx migrations are immutable). ✅

**Deferred items to record in `deferred-work.md` during dev:** (a) behavioral interrupt gate w/ positive control → 5.7; (b) `wasm-bindgen-test` gate for AC5 client-decay → test-infra story; (c) `PgFanoutPresenceBus` multi-node → Epic 8; (d) real Pg-UNLOGGED adapter conformance three-adapter suite if/when `PresencePort` gains a Pg adapter.
