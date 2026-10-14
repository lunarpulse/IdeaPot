# Deferred Work

Tracking items deferred from reviews. Pre-existing, out-of-scope, or lower-priority work surfaced but not actioned in the originating story.

## Deferred from: code review of 1-9-anchor-a-rich-markdown-comment-to-a-span-recorded-immutably (2026-07-03)

- Rapid double-click on the comment composer's Post button could theoretically double-submit before the `disabled` attribute re-renders in the DOM — narrow UI race, standard debounce concern, not specific to this story's core contract. [`crates/web/src/components/comment_composer.rs:34-68`]
- Provenance causation (`ProvenanceCausation`) is persisted to Pg JSONB metadata on write but never reconstructed by `LedgerReaderPort`/`reconstruct_event` — write-only today. Explicitly acknowledged as a "best-effort link" in the story's Dev Note 9; full DAG edges are Epic 10 (Story 10.1) scope. [`crates/adapters/src/pg/ledger.rs`]
- `ProvenanceCausation` is not covered by the hash-chain — stored as plain JSON metadata, not canonicalized/hash-chained. Same Epic-10 deferral as the read-path gap above.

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

## Deferred from: Story 1.6 — shared renderer (2026-07-01)

- **Full KaTeX JS-engine binding** — `latex2mathml` (pure Rust) covers v1 math rendering. If full KaTeX fidelity is needed later, swap to the `katex` crate (JS engine bindings via quick-js/duktape) behind the same `render` feature gate. The `ContentRenderPort` contract is unchanged. _[architecture.md D35; story 1.6 library recommendations]_
- **Client-side mermaid.js hydration** — server-side `merman` (pure Rust) renders static SVG for v1. Client-side mermaid.js interactive enhancement (hover tooltips, click-to-zoom) can be added as a WASM hydration step without changing the port contract. _[architecture.md D35; UX-DR32]_
- **Rendered content wire DTOs** — the port returns in-process `RenderedOutput`. If rendered HTML needs to be serialized for SSR→WASM transfer or caching, wire DTOs with serde derives belong in the wire crate. Deferred to **Story 1.7a+** (server-fn integration). _[architecture.md D13; Pattern-0]_
- **Accessibility of rendered output** — full a11y gate (NFR-6) on rendered HTML (ARIA roles on diagram containers, alt-text for SVGs, screen-reader-friendly math) belongs to **Story 1.7a** `A11yShellKeyflow` gate scope. This story produces well-structured HTML but doesn't enforce WCAG AA compliance. _[xtask/src/gates/mod.rs A11yShellKeyflow; NFR-6]_
- **DAG text alternatives for diagrams** — mermaid SVG diagrams need textual descriptions for provenance DAG accessibility. → **Story 10.1** _[UX-DR9]_
- **Property-based sanitizer conformance** — proptest/quickcheck: generate random HTML + XSS payload injection, assert no active content (`<script>`, `on\w+=`, `javascript:`) in `RenderedOutput.html`. Tests IdeaPot's ammonia integration, not ammonia itself. → **security hardening story** _[party-mode preflight: Murat finding #4]_
- **Domain provenance transition modeling** — when a human edits AI content, the domain decides the new epistemic tier (e.g., `MachineAsserted` → `ActivelyApproved`). The renderer already handles any tier the domain provides. The domain story modeling these transitions is a dependency for the full epistemic-badge lifecycle. → **Epic 6/7 (provenance FSM)** _[party-mode preflight: Sally finding #3]_
- **Sub-feature gates for `merman`/`latex2mathml`** — currently both are under the single `render` feature. Splitting into `render-diagrams` and `render-math` sub-features would isolate `merman` (significant dep tree) and `latex2mathml` (unmaintained since 2020), allowing the core markdown+sanitizer pipeline to compile without them. Deferring because the degradation code paths already handle the "renderer unavailable" case at runtime. → **additive enhancement** _[party-mode preflight: Amelia finding #5]_

## Deferred from: code review of 1-6-shared-renderer-server-side-markdown-diagrams-to-sanitized-output (2026-07-01)

- **`AssertUnwindSafe` soundness around caught merman panic** — `std::panic::catch_unwind(AssertUnwindSafe(..))` is used on `render_svg_sync` to prevent process crashes (spec intent met), but `HeadlessRenderer` does not appear to implement `UnwindSafe`; a caught panic could leave the cached renderer in a broken state for subsequent calls on the same `SharedRenderer`. Speculative; needs merman internals. Resolve by reconstructing the renderer post-panic (requires interior mutability, contradicting the immutable-state design) or documenting that a panic renders the instance unusable. [`crates/adapters/src/render.rs:152-154`]
- **Inline math cannot span multiple pulldown-cmark `Text` events** — `$*x*$` splits across `Text("$")` / emphasis / `Text("$")`, so per-event `process_inline_math` never matches; output stays literal. Degradation, not unsafe. Fix requires pre-scanning the whole markdown for math or accumulating across events (pipeline rearchitecture). v1 math fidelity. [`crates/adapters/src/render.rs:398-400`]
- **`RenderError::MissingEpistemicTier` is unreachable** — `ContentProvenance::AiDerived { tier }` structurally requires a tier, so the variant has no reachable return site; the defensive guard the spec mentions would need an API change (e.g. `tier: Option<EpistemicTier>`). Correct by construction today; clean up the slightly misleading doc or remove the dead variant if the type never evolves. [`crates/application/src/ports/render.rs:57-64`]
- **`mstyle` MathML element missing from sanitizer allowlist** — `latex2mathml` may emit `<mstyle>` for `\textstyle`/`\displaystyle`. Currently moot because MathML output bypasses ammonia entirely (injected as a trusted block); if the trusted-block sanitization gap is closed, add `mstyle` to the MathML tag set. [`crates/adapters/src/render.rs:61-66`]
- **Port-level provenance tests are vacuous** — `content_provenance_human_has_no_tier` and `content_provenance_ai_requires_tier` merely restate the enum with `matches!`. Low-value; replace with compile-time assertions or tests that invoke the renderer with valid/invalid provenance. [`crates/application/tests/render_port.rs:84-108`]
- **syntect output shape parsing is fragile** — `highlight_code` finds the first `>` and `strip_suffix("</pre>")` to wrap syntect output in `<code>`; assumes an exact `<pre style="…">…</pre>\n` shape. Current syntect produces this (examined, no concrete failure); also has an `expect("syntect ships at least one theme")` panic path. Harden if syntect's output format changes. [`crates/adapters/src/render.rs:218,226-234`]
- **Unnecessary `source.to_string()` copy in `render_mermaid`** — the diagram source is copied per render for closure-capture ergonomics around `catch_unwind`; `render_svg_sync` takes `&str`, so the copy is likely avoidable. Minor per-call allocation. [`crates/adapters/src/render.rs:149`]
- **Two-pole test not truly "default-on" (Disaster-flag #9)** — `sanitizer_two_pole.rs` carries a file-level `#![cfg(feature = "render")]`, so it only compiles under `--features render`. The xtask gate scanner discovers the function name via text match (it ignores inner attributes `#!`), so the gate stays green — but the test does not run in a default `cargo test`. Unavoidable for an adapter-backed two-pole test (it imports the feature-gated `SharedRenderer`); document the tension vs the "no `#[cfg(feature)]`" guidance, or evolve the scanner to require compilation. [`crates/adapters/tests/sanitizer_two_pole.rs:11`]

## Deferred from: Story 1.7a — design tokens, 3-view shell, command-palette skeleton & a11y gate (2026-07-01)

This story shipped the **structural** a11y floor (Option B — no browser): CSS token compilation, the 3-view shell SSR landmarks, the command-palette dialog, the focus-ring rule, and the `A11yShellKeyflow` xtask gate. All browser-interactive behavior is deferred to a dedicated test-infra story.

- **`wasm-bindgen-test` infrastructure (Tier 2)** — keyboard/focus tests (palette opens on `⌘K` and closes on `Esc`, focus trap contains Tab, view switching toggles Document/DAG, focus lands on the new view's heading after `g d`/`g e`) require `wasm-pack test --headless --chrome`. No such infrastructure exists. Either stand it up in a test-infra story or continue deferring. _[Story 1.7a Task 7 Tier 2; crates/web has no wasm-bindgen-test dev-dep]_
- **axe-core browser-based WCAG AA gate** — the `A11yShellKeyflow` gate enforces the structural checks enumerated in `run_a11y_shell_keyflow()` (ARIA landmarks, focus-ring CSS, `role="dialog"`, `aria-live`, `prefers-reduced-motion`, no raw hex). A full axe-core WCAG AA scan on the hydrated shell is deferred until CI has headless-browser infrastructure. _[AC3 "0 violations" scope note; xtask/src/main.rs run_a11y_shell_keyflow]_
- **Responsive breakpoint testing (Tier 3)** — the responsive collapse classes (`hidden md:block`, `hidden lg:flex`, etc.) are authored but cannot be verified without viewport simulation. Deferred until wasm-bindgen-test / Playwright infra lands. _[Story 1.7a Task 7 Tier 3]_
- **Focus-ring contrast verification on colored fills** — the `{focus-ring}` 2px outline clears the page surfaces (light 4.9–5.8:1, dark 4.8–5.9:1 per DESIGN.md), but contrast against future component fills (button-primary trust-teal, DAG node) is unverified until those components arrive. _[DESIGN.md Components → Focus; out-of-scope list]_
- **Command-palette visual selection highlight + full focus-trap Tab wrapping** — the skeleton tracks a `selected` index for Enter execution but does not render a highlight class (`<For>` provides no item index); the focus trap is best-effort autofocus only. Polish when the palette gains real registered actions. _[crates/web/src/components/command_palette.rs]_
- **Clock-port structural two-pole + real `SystemClock`/`UuidId` adapters — RE-DEFERRED from 1.3b** — this story is `web` + `server` + styling only ("no domain/kernel/wire changes"); it does NOT wire `ClockPort`/`IdPort` in the composition root. Re-defer to the first story that builds real server-side port wiring. _[deferred-work.md 1.3b entry; architecture.md D30/D31]_
- **Wire→domain translation layer — RE-DEFERRED from 1.5a** — server-side mapping `CommentAddedWire` ↔ `CommentAdded` still deferred; not this story's scope. _[deferred-work.md 1.5a entry; architecture.md D31]_
- **Rendered content wire DTOs (SSR→WASM transfer) — RE-DEFERRED from 1.6** — the shell renders placeholders, not real `ContentRenderPort` output. Wire DTOs for serialized rendered HTML belong with server-fn integration. _[deferred-work.md 1.6 entry; architecture.md D13]_

## Deferred from: code review of 1-7a-design-tokens-3-view-shell-command-palette-skeleton-a11y-gate (2026-07-01)

- `scan_raw_hex_colors` only matches exactly 6-digit hex (`#RRGGBB`), missing 3-digit hex shorthand and CSS named colors — matches the DESIGN.md convention (exclusively 6-digit palette) so no current gap, but would miss violations if a future contributor uses `#fff` or `red`. Harden if the palette ever adopts shorthand/named colors. [xtask/src/main.rs:690-751]
- No reactive listener for OS `prefers-color-scheme` changes after hydration — `setup_theme()` reads the system preference once at hydrate; a live OS-level light/dark switch mid-session won't update the UI until reload. Task 4 only requires read-once + manual override, which this satisfies; add a `MediaQueryList` change listener when live-theme-follow becomes a requirement. [crates/web/src/components/shell.rs:288-321]

## Deferred from: code review of 1-7b-session-list-home-entry-surface (2026-07-02)

- Same unconditional-setup-on-every-render pattern in `Shell` as the `AppLayout` patch applied this review — `register_nav_commands`/`setup_shell_keyboard` are called directly in `Shell`'s render body (not a run-once hook), so any re-render (density toggle, sheet open/close, view switch) re-pushes 5 duplicate `Command` entries (`CommandRegistry::register` is push-only) and leaks another `keydown` listener. Predates this diff (inherited from Story 1.7a's `Shell`); 1.7b only changed the function's parameters/body, not this architecture. Fix in the same pass as any future `AppLayout` listener work. [crates/web/src/components/shell.rs — `register_nav_commands`, `setup_shell_keyboard`]
- Empty state on `SessionListHome` is unreachable by any real user path — `PLACEHOLDER_SESSIONS` is a hardcoded 4-element `static`, so `.is_empty()` is always `false` in production; only the test-only `empty` prop reaches that branch. Real emptiness needs the Story 1.8 domain model. [crates/web/src/components/session_list_home.rs]
- `/session/new` could collide with a future real session literally id'd "new" once Story 1.8 wires real domain data; Dev Note #9 itself suggested `/session/new-placeholder` to avoid this. Flag for the Story 1.8 implementer. [crates/web/src/components/session_list_home.rs — `new_session_link`]
- `go_inbox`/`go_settings` remain empty no-op command callbacks, selectable in the palette while doing nothing. Unchanged from Story 1.7a. [crates/web/src/components/shell.rs — `register_nav_commands`]
- `last_g` chord-timing (`now - t < 500.0`) has no guard against a backward system-clock jump. Unchanged from Story 1.7a; only the "h" arm's action changed in this diff. [crates/web/src/components/shell.rs — `setup_shell_keyboard`]
- `focus_active_heading`'s selector now matches both `main h1[tabindex="-1"]` and `main h2[tabindex="-1"]`; `query_selector` returns the first DOM-order match, which could focus the wrong heading if both exist simultaneously. Low confidence — verify against `DocumentView`'s actual heading structure before treating as blocking. [crates/web/src/components/shell.rs — `focus_active_heading`]

## Deferred from: code review of 1-8-import-a-bmad-artifact-as-an-artifact (2026-07-02, Group 1: Domain + Kernel)

- `DomainError` missing `std::error::Error` impl — pre-existing across the domain crate, limits `?` ergonomics with error-handling frameworks. [crates/domain/src/lib.rs:31-54]
- Grapheme cluster boundary in `preview_text` — `chars()` can split multi-codepoint graphemes at the 80-char limit; cosmetic, low impact. [crates/domain/src/artifact/mod.rs:371-378]
- `decide` split into `decide_import`/`decide_reimport` rather than a single `decide(state, cmd)` dispatcher — spec says follow the reference pattern (`substrate/mod.rs`) which uses a single function, but two typed functions are a reasonable Rust deviation with no behavioral impact. [crates/domain/src/artifact/mod.rs:386-448]

## Deferred from: code review of 1-8-import-a-bmad-artifact-as-an-artifact (2026-07-02, Groups 2+3)

- Path traversal in `LocalFileAdapter` — no path validation, canonicalization, or sandboxing. By design for v1 (Dev Note 17: server-local-path only, self-hosting). Harden when browser-based file upload or remote acquisition lands (Epic 4). [crates/adapters/src/local_file.rs:43]
- No file-size limit on `LocalFileAdapter` import — `tokio::fs::read` slurps entire file into memory. Add a configurable limit when real file access constraints land (Epic 4). [crates/adapters/src/local_file.rs:43]
- Retry loop has no backoff/jitter — pre-existing pattern (identical to `command_handler.rs`, already deferred from 1-3a review). [crates/application/src/services/artifact_handler.rs:246]
- Wire DTOs have no `From`/`TryFrom` domain conversion — deferred per Dev Note 5a/1.5a (wire→domain translation layer). [crates/wire/src/lib.rs:162-235]
- `ArtifactSummary` returns nil/zero-filled summary for empty streams — matches existing `CommentThreadSummary` projection pattern. Revisit when consumer distinguishes "not found" from "empty stream." [crates/application/src/projections/artifact.rs:36]
- Import command registered on every render — pre-existing pattern from 1.7a (already deferred). [crates/web/src/components/session_list_home.rs:120]
- Placeholder session rows link to non-UUID ids — pre-existing from 1.7b; clicking them hits `load_artifact` which returns an error. Remove placeholders or disable links once real data is wired. [crates/web/src/components/session_list_home.rs:156]
- Server functions leak internal error details to client — standard v1/dev pattern. Sanitize error messages for production. [crates/web/src/routes.rs:104,130,144]
- Composition root (`AppState`) placed in `crates/web/src/app_state.rs` instead of spec-prescribed `crates/server/src/app_state.rs` — functionally correct (`#[cfg(feature = "server")]` gated) but a structural deviation. Move when the server crate gains real wiring. [crates/web/src/app_state.rs]
- Global `i` shortcut may fire while typing in import dialog — command palette lifecycle issue from 1.7a; shortcut registration needs key-event scoping. [crates/web/src/components/session_list_home.rs:80]
## Deferred from: code review of 2-1-constitution-as-data-model-shape-parameter-split (2026-07-05)

- No validation of numeric parameter domains — negative weights, thresholds outside [0,1], backstop < active window are all representable. Deferred to Story 2.5 (static admissibility validator). [`crates/domain/src/constitution/mod.rs:36-104`]
- No automated regeneration path for constitution golden vectors — throwaway test deleted; `cargo xtask regen-golden` only covers comment_added. Pre-existing tooling gap across all golden vector sets. [`crates/domain/tests/golden/`]
- Pre-existing CI failures (RESOLVED 2026-07-05): `COMPLETED_THROUGH_EPIC` bumped to 1; `LedgerPortConformance` moved from Epic 1 → Epic 3 (its two-pole mutant adapter depends on Pg SSI infra landing in Story 3.3); `while_let_on_iterator` converted to `for` in `compute_span_anchors`. All three resolved in the post-2-1-review cleanup.
- kernel CanonicalEncoder: Decimal scale check is `debug_assert` only (release builds skip it) and no assertion on duplicate map keys (`BTreeMap::insert` silently overwrites). Pre-existing kernel concerns, not introduced by this diff. [`crates/kernel/src/canonical.rs:148,181`]

## Deferred from: code review of story-2.2 (2026-07-06)

- `LazyConsensusPolicy::window_state` silently accepts `active_window_ms >= backstop_window_ms`, making `Backstop` unreachable — no guard, undocumented precondition. Same root cause as the 2.1 review's "no validation of numeric parameter domains" entry (backstop < active window); Story 2.5's admissibility validator covers both. [`crates/domain/src/constitution/mod.rs:430-446`]
- `ApprovalPolicy::decide` silently accepts `participants > electorate` (ratio > 1.0) without documenting the precondition — same Story 2.5 deferral as above. [`crates/domain/src/constitution/mod.rs:388-411`]

## Deferred from: code review of 2-4-roundopened-policy-slice-pin-event-sourced-policy-inputs (2026-07-07)

- `PolicySliceMismatch` guard structurally unreachable; AC1 write-time slice-extraction check untestable in v1 — after `SelfCheck::Match` proves `constitution_version(&folded)==pinned_hash` and `extract_policy_slice` is a pure clone, `extracted != pinned_hash` is provably false; no input can produce the variant. Spec-acknowledged forward-proofing for a future narrowing of `extract_policy_slice`; becomes reachable/relevant when extraction narrows. Do not read the guard as enforced today. [`crates/domain/src/deliberation/round.rs:75-82`]
- Golden reverse-field-order mutant is semi-tautological — the mutant is hand-rolled via `map_bytes_in_given_order` and never drives the production `CanonicalEncode`; the byte-exact replay test (`round_opened_reference_golden_replays_byte_for_byte`) is the real field-order guard. Strengthening would need a parallel perturbed encoder (disproportionate). [`crates/domain/tests/round_opened_golden.rs:30-39,95-114`]
- Service allows opening the same `round_id` twice with distinct `command_id`s — `expected_version = round_events.len() as u64` and idempotency is keyed only on `command_id`; a second open with a fresh command_id appends a second `RoundOpened` to the same stream. Single-open-per-stream enforcement is optimistic-concurrency against the pinned round → Epic 3 / Story 3-3 scope. [`crates/application/src/services/round_opening.rs:98,135-139`]
- `blast_radius` frozen without validation (negative/zero/scale>9) — `open_round` accepts any `Decimal`; the only scale guard is `CanonicalEncoder`'s `debug_assert!` (stripped in release), a latent determinism hole at the encoding boundary. Carried-not-consumed / reserved-for-Epic-5 input; add domain validation when Epic 5 clarification supplies it. [`crates/domain/src/deliberation/round.rs:23,88`]
- Projection/anchoring `_` wildcard match arms silently swallow `RoundOpened` (and any future variant) — pre-existing (NOT introduced by this diff); this story's own matches (`round_opening.rs:162-171`, `constitution_facts:227-238`) are exhaustive. The wildcards erode the closed-world totality guarantee for future `DomainEvent` variants, but `RoundOpened` is correctly ignored by read-models today. [`crates/application/src/projections/artifact.rs:69`, `comment.rs:105`, `comment_thread.rs:56`, `services/anchoring.rs:33`]
- Service receives a pre-minted `round_id` instead of minting via `IdPort` — Task 4 specified "mint round_id via IdPort"; the service takes `round_id` as an `OpenRoundInput` field and has no `IdPort` dependency (minting offloaded to "the edge"). Functionally harmless (Uuid either way; `debug_assert!(round.round_id == input.round_id)` still guards header/payload drift). [`crates/application/src/services/round_opening.rs:22-26`]

## Deferred from: Story 3.2 — ephemeral presence (2026-07-11)

- **Behavioral interrupted-stream differential gate** — Story 3.2 proves the structural half only: ephemeral frames have no SSE `id:` and no conversion into the durable event union. Presence has no legitimate durable completion, so a behavioral positive control here would be synthetic and vacuous. Story 5.7 must prove that completed generation records `GenerationProduced` while an interrupted `GenerationToken` stream records nothing. [`_bmad-output/planning-artifacts/epics.md#Story-5.7`; `xtask/src/gates/mod.rs::EphemeralFrameNoCommit`]
- **Headless browser gate for client-side silence decay** — the behavior ships in `PresenceRail`: a one-second browser tick recomputes age through shared `wire::presence_state`, and transport errors force at least `Away`. The required `wasm-bindgen-test`/headless-Chrome proof remains blocked on the repository-wide Tier-2 browser test-infrastructure story carried from Epic 1. [`crates/web/src/components/presence_chip.rs`; `crates/web/src/components/shell.rs`]
- **Multi-node `PgFanoutPresenceBus`** — v1 production traffic exercises `LocalPresenceBus`; PostgreSQL fan-out remains Epic 8 scope and can replace the bus at the single `SseState` composition call site. [`crates/application/src/services/presence.rs`; `crates/server/src/main.rs`]
- **Three-adapter PostgreSQL presence conformance suite** — `PgPresence` and its ignored Docker integration scenarios ship now; add the narrowed fault/cassette adapter and same-suite conformance when CI supplies PostgreSQL testcontainer execution. [`crates/adapters/src/presence/mod.rs`; `crates/adapters/tests/pg_presence.rs`]
