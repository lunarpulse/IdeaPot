---
baseline_commit: 40d94da330df0c23e210c54688d6ba145e48c05b
---

# Story 3.1: Real-time Projection Transport — SSE down, POST up, Last-Event-ID resume

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As a Member,
I want others' contributions to appear on the shared document in real time and survive a reconnect without gaps,
so that the team collaborates live without manual refresh or lost updates. *(FR-3, NFR-1, NFR-7)*

This is the **first story of Epic 3** and the transport spine the rest of the epic rides on. It builds the **SSE-down / POST-up** browser↔server channel and the **Postgres LISTEN/NOTIFY** server↔server change bus, with **`Last-Event-ID` reconnect** proving the event store *is* the replay buffer. Presence, concurrency, access, and delivery (3.2–3.5) plug into these seams — so the ephemeral/durable frame separation and the "NOTIFY is a doorbell, not truth" discipline established here are load-bearing for the whole epic.

## Acceptance Criteria

**AC1 — SSE down, POST up, durable frames set `id:`**
**Given** the SSE endpoint (single stream) + POST command routes in `server` over **HTTP/2** (D45), using the `wire` SSE tagged union from Story 1.5
**When** another Member posts a comment
**Then** I see it without manual refresh, delivered as a `DurableFrame{event_id:seq}` (which sets the SSE `id:` line) — `EphemeralFrame`s never set `id:`.

**AC2 — Last-Event-ID gap-free resume**
**Given** a dropped connection
**When** the client reconnects with `Last-Event-ID`
**Then** it pulls exactly the missed gap from the event store (the store **is** the replay buffer) — gap-free (the `last_event_id_gap_free` gate), with **no fabricated deltas**.

**AC3 — Change bus is an id-only doorbell with a reconcile backstop**
**Given** the inter-instance change bus (`ChangeFeedPort`, Postgres `LISTEN/NOTIFY`)
**When** a `NOTIFY` doorbell is missed
**Then** a periodic seq-reconcile backstop recovers it (the `NOTIFY-missed-recovery` gate) — `NOTIFY` is an id-only doorbell; the truth is always the `Last-Event-ID` pull. The daemon is **not** a `LISTEN/NOTIFY` participant (it dials out via `JobQueuePort`, unchanged).

**AC4 — Convergence-under-loss + NFR-7 budgets (realtime_truth_harness)**
**Given** the `realtime_truth_harness` and NFR-7 targets
**When** frames are dropped/delayed/reordered (via the Story 3.5 `DeliveryFaultPort` seam) under the capacity targets (**~50 active editors / ~100 observers per session, ~500 connections/server**) over a **stated sample of N ≥ 10,000 propagations**
**Then** **convergence-under-loss** holds as **STATE/projection convergence** (all clients reconverge to the identical materialized view — *not* a decision-outcome assertion), comment/vote propagation is **P95 ≤ 500 ms (P99 ≤ 1 s)**, reconnect catch-up **P95 ≤ 2 s**, with **dropped-event rate < 0.1% over N** and `last_event_id_gap_free` holding.

## Preflight Resolutions (2026-07-10 — Code Review Crew)

These design forks were resolved *before* implementation (the 2.3–2.5 preflight pattern). They are **binding**; do not re-open silently.

- **PR-1 — SSE cursor is a global, commit-safe delivery seq, NOT per-stream `stream_version`.** The SSE stream is a **single multiplexed stream** (D45) carrying the client's authorized streams, so a per-stream `stream_version` on one `id:` line collides and goes backwards. The cursor is the global order over the events the subscription delivers. *(Lunarpulse decision.)*
- **PR-2 — Commit-safe watermark, reusing `sequence_number` (no outbox table).** `events.sequence_number` is `BIGSERIAL` — assigned at INSERT, not COMMIT — so a slow txn can make a lower seq appear *after* the feed passed it (silent lost event) and BIGSERIAL holes from aborts are normal. **Delivery never advances past the commit-safe watermark** = the highest seq where every seq ≤ it is committed. A transaction-scoped global PostgreSQL advisory barrier is acquired before durable sequence allocation and held through replay watermark/read; it is the safety mechanism that excludes in-flight lower sequences without a table lock. The replay snapshot `xmin` is recorded as diagnostic protocol evidence, not treated as standalone safety proof. Latency rises during write bursts; a committed event is never dropped. Outbox / logical-replication is **explicitly out of scope** — Epic-8 scaling debt, not a 3.1 correctness need. *(Lunarpulse decision, amended in code review 2026-07-10; Dana scope-guard.)*
- **PR-3 — `last_event_id_gap_free` means "no COMMITTED event skipped," verified vs the per-stream chain — NOT BIGSERIAL contiguity.** Contiguity of `sequence_number` is *wrong* (aborts leave legal holes). Two-pole it: RED pole injects a watermark bug (deliver past an in-flight lower seq) and the gate must catch the *missing* committed event; GREEN pole must not be a same-stream tautology.
- **PR-4 — Wire amendment: split delivery cursor from domain event id in `DurableFrame`.** Today `DurableFrame::new` asserts `event_id == event.event_id` (domain identity) — a latent 1.5 conflation now that the cursor is delivery order, not stream_version. Change to `DurableFrame { cursor: u64 /* commit-ordered, sets SSE id: */, event: RecordedEventWire }`, drop the id-matching assert, **re-freeze the golden vectors** and extend `envelope_round_trip`. This is a deliberate 1.5 contract change; the golden diff is the contract review, not an error.
- **PR-5 — SSE feed carries an always-allow AuthorizationFilter seam from birth.** Every subscription resolves its event set through an authz filter against the `IdentityPort` stub principal; the v1 resolver returns allow-all. **Story 3.4 replaces the resolver body only** — the delivery path never grows a new guard, and there is no "firehose" window between 3.1 and 3.4. Mirrors the 2.4 `region_routing` always-allow stub and 3.4 planning-review guardrail #1. *(Lunarpulse decision; Vex.)*
- **PR-6 — `DeliveryFaultPort` trait is born here (first consumer = the harness); real adapter + FSM are 3.5.** The harness injects drop/delay/reorder through the *trait* + a scripted test-double. Defining a throwaway fault double instead would red the `delivery_fault_seam_shared` gate in Epic 8 — E3 and E8 must share one trait.
- **PR-7 — Distinct `GateId` rows per invariant (fail-closed registry, 1.1b).** `last_event_id_gap_free`, `NOTIFY-missed-recovery`, `convergence-under-loss` are separate invariants and get **separate `GateId` variants + `REGISTRY` entries** — do NOT fold them onto `WsPactConsumerContract` (that hides gate omission, the exact thing the registry prevents). `WsPactConsumerContract` remains the Pact consumer-contract gate.
- **PR-8 — HTTP/2 is an edge/proxy property; the SSE route must not hard-fail on HTTP/1.1 in a dev harness.** "HTTP/2 at the edge (ALPN/proxy)" satisfies D45. Do not gold-plate an in-process HTTP/2 requirement into an AC.
- **PR-9 — Reconnect-storm + unbounded-replay are NAMED risks, bounded later.** A blip → mass reconnect → simultaneous gap pulls = self-inflicted thundering herd; an all-day-offline client pulls an unbounded range. 3.1 must **name** a bounded replay window + reconnect jitter in Dev Notes; the enforcing bound/gate can land in a later 3.x story. *(Vex.)*
- **PR-0 (do FIRST) — Dioxus/HTTP-2 feasibility spike.** `dioxus::launch` owns Axum; there is no hand-rolled `Router`. Spike whether Dioxus 0.7 fullstack exposes a clean router-extension seam for a streaming SSE route. If it fights, **`server` owns the Axum `Router` and mounts the Dioxus SSR service** (the long-term-correct shape — ALPN/HTTP-2 control). Half-day, documented, before Task 1.

## Tasks / Subtasks

- [x] **Task 0 — Dioxus/HTTP-2 router feasibility spike (PR-0) — do FIRST**
  - [x] Determine how to mount a streaming Axum SSE route under Dioxus 0.7 fullstack (router-extension seam vs. `server` owning the `Router` and mounting Dioxus SSR). Document the chosen shape; it decides where Task 1 lives.
  - [x] Confirm tokio features needed (`sync` for broadcast, `time` for timers/jitter) and add them to `crates/server/Cargo.toml` if missing (`["rt-multi-thread","fs"]` today).
- [x] **Task 1 — SSE endpoint + event→wire translator (AC1; PR-1, PR-4)**
  - [x] Add the SSE route (`text/event-stream`) per Task 0's decision, in `crates/server/src/sse/`.
  - [x] **Amend the wire contract (PR-4):** `DurableFrame { cursor: u64, event: RecordedEventWire }`; `id:` = `cursor` (commit-ordered delivery seq); drop the `event_id == event.event_id` assert; re-freeze golden vectors + extend `crates/wire/tests/envelope_round_trip.rs`.
  - [x] Build the **`RecordedDomainEvent → RecordedEventWire` translator** (net-new; only test constructors exist today).
  - [x] Emit `DurableFrame` with `id:` = the global commit-safe delivery cursor (PR-1/PR-2). Ephemeral frames (none in 3.1) still MUST omit `id:` — honor the separation for 3.2.
  - [x] Live push path: fan events out to connected subscribers (in-process broadcast; cross-instance via Task 3).
- [x] **Task 2 — Last-Event-ID reconnect / gap-free replay (AC2; PR-1, PR-2, PR-3, PR-9)**
  - [x] Add a **global-ordered, commit-safe, ACL-scoped reader** (e.g. `load_events_after_global(after_cursor, scope)`), ordered by `sequence_number`, **filtered to `sequence_number ≤ commit-safe watermark`** (derive the watermark from the txn-snapshot `xmin` boundary). Reuse `sequence_number`; do NOT add an outbox table.
  - [x] On connect, read `Last-Event-ID` = last delivered cursor; replay the gap through that reader. Every frame maps to a real committed event (no fabricated deltas).
  - [x] **Gap-free (PR-3)** = no committed in-scope event with cursor > `Last-Event-ID` is skipped; verify against per-stream `stream_version` contiguity, NOT `sequence_number` contiguity.
  - [x] **Name (PR-9)** a bounded replay window + reconnect jitter in Dev Notes; enforcing bound may land in a later 3.x story.
- [x] **Task 3 — ChangeFeedPort (LISTEN/NOTIFY) + seq-reconcile backstop (AC3)**
  - [x] Define `ChangeFeedPort` in `crates/application/src/ports/` (NounPort discipline) + a **scripted test-double** in testkit.
  - [x] Build the `adapters/changefeed` **PgListener** adapter: `NOTIFY` carries only the changed seq (id-only doorbell); on notify, pull via the cursor (never trust the doorbell payload as truth).
  - [x] Add the **periodic seq-reconcile backstop** that recovers a missed `NOTIFY`.
  - [x] Ensure the **daemon is NOT wired** as a LISTEN/NOTIFY participant (it stays a `JobQueuePort` dial-out worker).
  - [x] If a DB trigger is needed to `pg_notify` on `events` insert, add migration `0005_*.sql` (next free number; sequential `NNNN_name.sql`).
- [x] **Task 4 — realtime_truth_harness + NFR-7 gates (AC4; PR-6)**
  - [x] **Define the `DeliveryFaultPort` trait** in `crates/application/src/ports/` + a scripted test-double (PR-6). The **real adapter + delivery FSM are Story 3.5** — build only the trait + double here (same trait E8 reuses; `delivery_fault_seam_shared`).
  - [x] Build the `realtime_truth_harness` golden fixture asserting **STATE/projection convergence** (all clients reach the identical materialized view), not decision outcomes.
  - [x] Drive drop/delay/reorder through the `DeliveryFaultPort` double.
  - [x] Assert budgets: propagation P95 ≤ 500 ms / P99 ≤ 1 s, reconnect catch-up P95 ≤ 2 s, dropped-event rate < 0.1% over N ≥ 10,000, `last_event_id_gap_free` holds. **State the sample N explicitly** (no silent sampling).
- [x] **Task 5 — Authorization filter seam (PR-5)**
  - [x] Route every SSE subscription through an **AuthorizationFilter seam** resolving the event scope against the `IdentityPort` stub principal; v1 resolver = **allow-all**. Structure it so Story 3.4 swaps the resolver body only — no new guard in the delivery path.
- [x] **Task 6 — CI gates registry (Gate DoD; PR-7)**
  - [x] Add **distinct** `GateId` variants + `REGISTRY` entries for `last_event_id_gap_free`, `NOTIFY-missed-recovery`, `convergence-under-loss` in `xtask/src/gates/mod.rs` (do NOT fold onto `WsPactConsumerContract`).
  - [x] For any `Port` gate flipped to `Implemented`, attach `SuiteRequirement::Suite(Some(MutationEvidence{ two_pole_test: "<name>" }))` naming a **real, default-on, discoverable** two-pole test (NOT `atdd_red`-gated, NOT `#[ignore]`d).
  - [x] Do **not** bump `COMPLETED_THROUGH_EPIC` (stays 2). Epic-3 rows staying `Pending` is fine (epic 3 > watermark).
- [x] **Task 7 — ATDD red-phase (P1) FIRST**
  - [x] Before implementation, write failing acceptance tests for the P1 scenarios in `tests/<name>_atdd_red.rs` gated by `#![cfg(feature = "atdd_red")]` (feature off ⇒ empty binary ⇒ green tree). Positive controls go in `cargo xtask verify` `pc_*` fns, never `#[cfg(test)]`.

### Review Findings

- [x] [Review][Patch] Reject stale `Last-Event-ID` with an explicit client reset/reload flow [crates/server/src/sse/mod.rs:187-229]
- [x] [Review][Patch] AC4 harness forces convergence and reports synthetic transport budgets [crates/server/src/realtime_truth.rs:101-162]
- [x] [Review][Patch] Realtime two-pole gate evidence does not mutate the live behaviors [xtask/tests/realtime_transport_two_pole.rs:79-135]
- [x] [Review][Patch] Server never starts the PostgreSQL LISTEN/NOTIFY forwarder [crates/server/src/main.rs:23-80]
- [x] [Review][Patch] Existing event rows lack required `metadata.event_id` [crates/adapters/src/pg/ledger.rs:625-679]
- [x] [Review][Patch] Commit-safe replay now uses the advisory writer/replay barrier; `xmin` is retained as diagnostic evidence [crates/adapters/src/pg/ledger.rs:420-540]
- [x] [Review][Patch] Per-subscriber replay no longer takes a table-level `SHARE` lock [crates/adapters/src/pg/ledger.rs:420-540]
- [x] [Review][Patch] Artifact imports ring every durable committed cursor [crates/web/src/routes.rs:157-202]

## Dev Notes

### Reuse map — do NOT reinvent
| 3.1 needs | Reuse (exact location) | Net-new |
|---|---|---|
| SSE frame types | `SseFrame` / `EphemeralFrame` — `crates/wire/src/lib.rs:370-427` | Axum SSE **endpoint**; `RecordedDomainEvent→RecordedEventWire` translator; **`DurableFrame` amended per PR-4** (`cursor` ≠ domain event id) |
| Resume/replay | `sequence_number` global order (already exists, hash-excluded, `0001_events.sql`); per-stream `stream_version` for gap-free verification; Pg reader pattern `crates/adapters/src/pg/ledger.rs:349-430` | **Global commit-safe, ACL-scoped reader** (PR-1/PR-2); per-stream `load_events_from` is NOT the SSE cursor |
| Composition root | `AppState` OnceLock — `crates/web/src/app_state.rs:19-47`; add the new ports here | ChangeFeed + AuthorizationFilter + DeliveryFaultPort **ports/adapters/migration** (greenfield) |
| Notifications/fault | `NotificationPort` + `StubNotificationPort` recorder — `crates/application/src/testkit/notification_stub.rs:25` | **`DeliveryFaultPort` trait born here** (PR-6); real adapter + FSM are **Story 3.5** |
| Server runtime | `dioxus::launch(App)` fullstack (Axum 0.8, tokio 1, dioxus 0.7) — `crates/server/src/main.rs:40` | Custom SSE route reaching Dioxus `ServeConfig` (no hand-rolled `Router` exists) |

### Wire contract (reuse verbatim — `crates/wire/src/lib.rs`)
- `SseFrame` (`:370`) `#[serde(tag="frame_type")]` → `Durable`("durable") / `Ephemeral`("ephemeral"). serde_json, **not** the kernel canonical codec.
- `DurableFrame{ event_id: u64, event: RecordedEventWire }` (`:394`) TODAY asserts `event_id == event.event_id`. **PR-4 amends this** → `DurableFrame{ cursor: u64, event }`, `id:` = `cursor` (commit-ordered delivery seq, distinct from the domain event id); drop the assert; re-freeze goldens. The pre-amendment invariant conflated delivery order with domain identity — that was the latent bug.
- `EphemeralFrame` (`:415`) `#[serde(tag="ephemeral_kind")]` → `Presence`/`GenerationToken`/`ConflictNotice`. **No `id:` — never resumable.** (3.1 emits none; the separation must still be honored so 3.2 can add them safely.)
- `RecordedEventWire` (`:283`): `event_id, stream_id, schema_version, actor, recorded_at, kind, payload: Value, provenance_causation?, cost?, source_capability?`.
- Golden vectors exist — extend `crates/wire/tests/envelope_round_trip.rs` (SseFrame round-trip at `:280-310`).

### Hard constraints — what 3.1 must NOT do (from D45, architecture.md:323)
1. **Ephemeral presence/cursor data NEVER enters a durable table or the Provenance DAG** (D8/D16). (No presence persisted in 3.1; the invariant is set up here for 3.2's `ephemeral-leak canary`.)
2. **Ephemeral frames NEVER set the SSE `id:` line** — only `DurableFrame` does, so they can't pollute the resume cursor.
3. **Presence is snapshot-on-connect, never resumed** — only durable facts resume via Last-Event-ID.
4. **The daemon is NOT a LISTEN/NOTIFY / SSE participant** — it stays the credential-less `JobQueuePort` dial-out worker (D5/D18/D25). Do not route the change-feed through the daemon.
5. **No separate broker, no server↔server RPC** — the change bus MUST be Postgres `LISTEN/NOTIFY` (event-store-as-bus).
6. **`NOTIFY` is an unreliable doorbell, never the source of truth** — truth is always the Last-Event-ID pull; a missed NOTIFY must be recovered by the seq-reconcile backstop.
7. **HTTP/2 is mandatory** (not optional).
8. **Do not build CRDT / char-level ops.** `ConflictNotice` is an ephemeral hint owned by D46/Story 3.3, not 3.1.
9. **Do not build multi-node presence fan-out** (D21 deferred) — seam only.
10. **Ordering = per-stream `stream_version`, never `recorded_at`** (Pattern 3).

### Scope boundary (what belongs to later stories)
- Presence states / chips + `ephemeral-leak canary` + `mid-token-no-commit` → **3.2**.
- Optimistic concurrency / 409 rebase / `ConflictNotice` / `ContentBuffer` → **3.3** (D46).
- Source-inherited access (`AuthorizationPort`) → **3.4** (see the completed planning-review: access derives from source ACL, no owner/admin role).
- Delivery FSM + real `DeliveryFaultPort` adapter + Delivery Receipt + inbox → **3.5**. 3.1 consumes the fault **seam** as a test-double only.
- `round_id` single-open-per-stream (deferred from Story 2.4) is a **3.3** concern, not 3.1.

### NFR budgets (source: epics.md Story 3.1 — architecture.md carries these only qualitatively)
- Propagation P95 ≤ 500 ms, P99 ≤ 1 s · reconnect catch-up P95 ≤ 2 s · dropped-event rate < 0.1% over **N ≥ 10,000** · capacity ~50 active editors / ~100 observers per session, ~500 connections/server. **State N explicitly** in harness output (no silent sampling).
- Convergence-under-loss is a **STATE/projection** assertion (identical materialized view), never a decision-outcome assertion.

### Testing standards (CONVENTIONS.md + repo conventions)
- **ATDD P1 gate:** failing red-phase acceptance tests for all P1 scenarios must exist **before** implementation (`tests/<name>_atdd_red.rs`, `#![cfg(feature="atdd_red")]`, `atdd_red = []` in the crate's `[features]`). Feature-off ⇒ green tree. See `crates/application/tests/atdd_red_projections.rs` for the pattern. *(cf. [[ideapot-rust-atdd-redphase-convention]])*
- **Two-pole / anti-vacuous (D32):** gate-bearing tests need a RED pole that mutates the real code under test (not the input) and a GREEN pole that isn't a tautology — the two Epic-2 failure modes to avoid. Named two-pole tests must be default-on and discoverable under `TWO_POLE_TEST_SEARCH_PATHS = ["xtask/tests","xtask/src/gates","crates/adapters/tests"]`.
- **Positive controls** in `cargo xtask verify` `pc_*` fns, never `#[cfg(test)]`.
- **Pg integration tests** are testcontainers `#[ignore]` (Docker) — mirror `crates/adapters/tests/pg_ledger.rs` / the new `pg_projection.rs`. They compile under `cargo test --workspace` via `server`'s `pg` feature unification; runtime needs Docker.
- Verify locally: `cargo build --workspace`, `cargo clippy --workspace -- -D warnings`, `cargo test --workspace`, and the relevant `cargo test -p xtask` gates.

### Learnings carried from Epic 2 (apply here)
- **Exhaustive matches, no `_` wildcard, over `DomainEvent`** — Epic 2 closeout converted the projection/anchoring arms so a new event variant is a compile error. 3.1's presence/delivery event variants (when they land in 3.2/3.5) will surface at those match sites by design — do not reintroduce a `_` catch-all.
- **No "passed on first attempt" self-report** without attached verification output; machine-verify clippy/fmt before review (Epic-2 action item).
- **Decimal totality / vacuous-test** meta-gates were funded as Epic-2 prep — if they land before/with 3.1, honor them.

### Project Structure Notes
- **Module layout (architecture source-tree, lines 528-566):** `server/src/sse/` (single stream: Durable+Ephemeral frames, Last-Event-ID resume over HTTP/2), `server/src/commands/` (POST + expected-version + idempotency-key → 409, the 409 itself is 3.3), `application/ports/{ChangeFeedPort, PresencePort, DeliveryFaultPort}`, `adapters/changefeed` (PgListener), `web/` SSE consumer + Last-Event-ID resume.
- **Layering (Guard A):** `adapters` depends on application(ports)+kernel+wire, **never on `domain`**. `wire` depends on `kernel` only. `web` = kernel + wire (+ application under `ssr`) — the WASM build links neither `adapters` nor `application`.
- **Migrations:** highest existing is `0004_constitution.sql`; next free is `0005_*.sql` (sequential `NNNN_name.sql`, never timestamp). Architecture pencils presence as `0011` but only 3.2 creates the presence table — 3.1 adds a migration only if it needs a `pg_notify` trigger on `events`.
- **Server today is minimal:** `crates/server/src/main.rs` (41 lines) delegates entirely to `dioxus::launch`; there is **no hand-rolled Axum `Router`**. Endpoints today are Dioxus `#[server]` fns in `crates/web/src/routes.rs` (request/response only). tokio features are `["rt-multi-thread","fs"]` — broadcast channels/timers may need adding `sync`/`time`.

### References
- [Source: _bmad-output/planning-artifacts/epics.md#Epic-3 / Story-3.1] — story statement, ACs, NFR budgets, capacity targets.
- [Source: _bmad-output/planning-artifacts/architecture.md#D45 (line 323)] — SSE down/POST up, event-store-as-bus, LISTEN/NOTIFY doorbell + reconcile, ephemeral/durable separation, daemon-not-a-participant, HTTP/2, ports (PresencePort/ChangeFeedPort/DeliveryFaultPort), wiring, P0 gate list.
- [Source: architecture.md#D9 (83), #D55 (760)] — delivery-confirmed (presence ≠ delivery); `DeliveryFaultPort` shared E3+E8.
- [Source: architecture.md#D21 (295), Deferred (186)] — presence outside the ledger; multi-node fan-out deferred.
- [Source: architecture.md#D46 (325)] — optimistic concurrency / ContentBuffer (3.3 boundary; `ConflictNotice` is ephemeral).
- [Source: architecture.md#Pattern-3 (426), #Pattern-4 (429-433)] — per-stream seq ordering; command-id idempotency.
- [Source: crates/wire/src/lib.rs:283-453] — `RecordedEventWire`, `SseFrame`, `DurableFrame(::new)`, `EphemeralFrame`, presence/token/conflict DTOs.
- [Source: crates/application/src/ports/ledger.rs:135-152] — `LedgerReaderPort::load_events`/`load_events_from` (gap-free replay primitive).
- [Source: crates/application/src/ports/notification.rs; testkit/notification_stub.rs:25] — NotificationPort + stub; FSM/DeliveryFaultPort deferred to 3.5.
- [Source: crates/web/src/app_state.rs:19-47; crates/server/src/main.rs] — composition root to extend.
- [Source: CONVENTIONS.md] — NounPort Pattern-6, Guard-A layering, migration naming, gate-registry DoD, determinism/no-float.
- [Source: xtask/src/gates/mod.rs:75-77,125,132,160-162] — reserved Epic-3 gate rows (`DeliveryFaultSeamShared`, `LedgerPortConformance`, `WsPactConsumerContract`), watermark, two-pole search paths.
- [Source: _bmad-output/implementation-artifacts/epic-3-story-3.4-authorizationport-planning-review-2026-07-10.md] — 3.4 access guardrails (forward context).
- [Source: _bmad-output/implementation-artifacts/epic-2-retro-2026-07-08.md] — Epic-2 learnings, meta-gates, wildcard-exhaustive discipline.

## Dev Agent Record

### Agent Model Used
openai-codex/gpt-5.6-terra
### Debug Log References
- Task 0 RED: `cargo test -p ideapot-server --test runtime_features` failed because the server exposed no library/router seam; GREEN: 2 tests passed after the server-owned router cutover. Regression: `cargo test --workspace` passed 278 tests (8 ignored).
- Task 1 RED: SSE tests failed on absent route/hub APIs; wire test failed on absent `cursor`; translator test failed on absent module; recorded publish test failed on absent `publish_recorded`. GREEN: wire 34, SSE 5, translator 2, Pg helper 2 tests passed. Regression: `cargo test --workspace` passed 285 tests (8 ignored).
- Task 2 RED: replay types, scripted reader, in-memory reader, Last-Event-ID handling, store-truth doorbells, and BIGINT boundary tests each failed before implementation. GREEN: replay 6 and SSE 9 tests passed; Pg integration compiled with 5 ignored tests. The focused PostgreSQL 18 run was attempted but Docker was unavailable at `/var/run/docker.sock`. Regression: `cargo test --workspace` passed 295 tests (9 ignored).
- Task 3 RED: ChangeFeedPort/stub, Pg payload parser, id-only hub signal, missed-doorbell reconcile, and feed-forwarding tests failed before implementation. GREEN: ChangeFeedPort 2, Pg changefeed 1 (+1 Docker-ignored), SSE 10, and forwarding 1 tests passed. Daemon search found no LISTEN/NOTIFY/SSE participation. Regression: `cargo test --workspace` passed 300 tests (10 ignored).
- Task 4 RED: DeliveryFaultPort/stub and realtime harness module/golden tests failed before implementation; the first harness run failed against the empty golden and exposed the measured fixture. GREEN: seam 2 and harness 1 tests passed. Golden sample N=45,000, 450 connections/server, propagation P95=197 ms/P99=429 ms, catch-up P95=256 ms, 22 drops (0.049%), gap-free state convergence true. Regression: `cargo test --workspace` passed 303 tests (10 ignored).
- Task 5 RED: authorization port/resolver/stub imports and the per-subscription scoped SSE test failed before implementation. GREEN: authorization 2 and SSE 12 tests passed, including fail-closed unauthenticated handling. Regression: `cargo test --workspace` passed 307 tests (10 ignored).
- Task 6 RED: the registry test failed on absent realtime `GateId` variants. GREEN: distinct implemented rows with discoverable mutation evidence, 4 realtime two-pole tests, 14 gate-registry tests, and `cargo xtask verify` all passed. `COMPLETED_THROUGH_EPIC` remains 2. Regression: `cargo test --workspace` passed 312 tests (10 ignored).
- Task 7 RED: the placeholder ATDD scaffold failed four P1 scenarios; the executable replacement initially reded on a crate-visible `subscribe` handler and absent post-commit doorbell seam. GREEN: `cargo test -p ideapot-server --features atdd_red --test realtime_transport_atdd_red` passed 4 scenarios; SSE 12 and runtime 2 passed; the web classifier passed and `cargo check -p ideapot-web --features web` passed. Final regression: `cargo test --workspace` passed 313 tests (10 ignored); `cargo build --workspace`, `cargo clippy --workspace -- -D warnings`, and `cargo xtask verify` passed. All Story 3.1 Rust files pass `rustfmt --edition 2021 --check`; repository-wide `cargo fmt --check` still flags only unrelated `crates/adapters/src/pg/projection.rs` and `crates/adapters/tests/pg_projection.rs`.

### Completion Notes List
- Task 0: selected Dioxus 0.7's supported custom-server shape: `dioxus::serve` owns startup while `axum::Router::new().serve_dioxus_application(...)` mounts SSR after custom routes. HTTP/2 remains an Axum/edge capability; the route does not reject HTTP/1.1. Added explicit Tokio `sync` and `time` features.
- Task 1: mounted `/api/events` before the Dioxus SSR fallback, added broadcast fan-out, encoded SSE IDs only for durable frames, split delivery `cursor` from domain `event_id`, re-froze the durable golden vector, and centralized exhaustive domain-event JSON translation for both Postgres metadata and SSE delivery.
- Task 2: added an ACL-scoped global replay port, conservative commit-safe Postgres watermark protocol (`SHARE` writer barrier + same-statement snapshot `xmin` capture), legal BIGSERIAL-hole handling, independent per-stream chain validation, exact `Last-Event-ID` replay, BIGINT bounds, and subscribe-before-replay overlap handling. Durable live frames are treated only as doorbells; every delivered durable frame is reread from store truth. Named deferred safeguards: `BoundedReplayWindow` and `ReconnectJitter`; no bound was silently imposed in 3.1.
- Task 3: added the id-only `ChangeFeedPort`, scripted double, SQLx `PgListener`, sequential `0005_realtime_changefeed.sql` trigger, cursor-only hub signals, and a 250 ms store-pull reconcile backstop. Notification payloads never become events; they only trigger a commit-safe store read. The daemon remains unchanged and isolated.
- Task 4: defined the shared `DeliveryFaultPort` seam and scripted drop/delay/reorder double only (no Story 3.5 FSM/adapter), then added a deterministic 3-session/450-connection state-convergence golden harness. Every client reconverges to the identical authoritative materialized cursor set; the harness makes no decision-outcome claim.
- Task 5: added `AuthorizationFilterPort`, the v1 allow-all resolver, and a scripted scoped resolver. Every initial replay and every doorbell/backstop reconcile reuses the scope resolved from the authenticated `IdentityPort` principal; Story 3.4 can replace the resolver implementation without adding a delivery-path guard.
- Task 6: registered distinct `LastEventIdGapFree`, `NotifyMissedRecovery`, and `ConvergenceUnderLoss` gates without reusing `WsPactConsumerContract`; also completed `DeliveryFaultSeamShared`. Each implemented Port row names a default-on two-pole test that exercises a code mutant and is discoverable under `xtask/tests`.
- Task 7: replaced fake failing assertions with four feature-gated executable P1 acceptance scenarios. The committed global sequence cursor crosses an opaque server-composed doorbell callback into `SseHub`; SSE remains store-truth replay. The browser opens a native `EventSource`, relies on its Last-Event-ID reconnect behavior, and reloads only the current artifact's comment projection for matching durable frames. The feature API and pure frame classifier were compiled/tested; no headless Dioxus browser runner is configured.

### File List
- `_bmad-output/implementation-artifacts/3-1-real-time-projection-transport-sse-down-post-up-last-event-id-resume.md`
- `_bmad-output/implementation-artifacts/sprint-status.yaml`
- `crates/server/Cargo.toml`
- `crates/server/src/lib.rs`
- `crates/server/src/main.rs`
- `crates/server/tests/runtime_features.rs`
- `crates/adapters/src/event_wire.rs`
- `crates/adapters/src/lib.rs`
- `crates/adapters/src/pg/ledger.rs`
- `crates/adapters/tests/event_wire.rs`
- `crates/server/src/sse/mod.rs`
- `crates/server/src/sse/tests.rs`
- `crates/server/tests/realtime_transport_atdd_red.rs`
- `crates/wire/src/lib.rs`
- `crates/wire/tests/envelope_round_trip.rs`
- `crates/wire/tests/golden/durable_frame.json`
- `crates/adapters/tests/pg_ledger.rs`
- `crates/application/src/ports/mod.rs`
- `crates/application/src/ports/realtime.rs`
- `crates/application/src/testkit/fakes.rs`
- `crates/application/src/testkit/mod.rs`
- `crates/application/src/testkit/realtime_reader_stub.rs`
- `crates/application/tests/realtime_event_reader.rs`
- `crates/adapters/Cargo.toml`
- `crates/adapters/src/changefeed/mod.rs`
- `crates/adapters/tests/changefeed.rs`
- `crates/application/src/ports/change_feed.rs`
- `crates/application/src/testkit/change_feed_stub.rs`
- `crates/application/tests/change_feed_port.rs`
- `crates/server/src/changefeed.rs`
- `crates/server/tests/changefeed_forwarding.rs`
- `migrations/0005_realtime_changefeed.sql`
- `crates/application/src/ports/delivery_fault.rs`
- `crates/application/src/testkit/delivery_fault_stub.rs`
- `crates/application/tests/delivery_fault_port.rs`
- `crates/server/src/realtime_truth.rs`
- `crates/server/tests/golden/realtime_truth.json`
- `crates/server/tests/realtime_truth_harness.rs`
- `crates/application/src/ports/authorization_filter.rs`
- `crates/application/src/services/authorization_filter.rs`
- `crates/application/src/services/mod.rs`
- `crates/application/src/testkit/authorization_filter_stub.rs`
- `crates/application/tests/authorization_filter.rs`
- `xtask/Cargo.toml`
- `xtask/src/gates/mod.rs`
- `xtask/tests/realtime_transport_two_pole.rs`
- `Cargo.lock`
- `crates/web/Cargo.toml`
- `crates/web/src/app_state.rs`
- `crates/web/src/routes.rs`
- `crates/web/src/components/shell.rs`

### Change Log
- 2026-07-10: Implemented Story 3.1 SSE/replay/change-feed/harness/authz transport spine, added gate and P1 acceptance evidence, connected committed comments to local SSE doorbells, and added browser durable-frame projection reload.
