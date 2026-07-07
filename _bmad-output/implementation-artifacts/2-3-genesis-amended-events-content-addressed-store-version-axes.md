---
baseline_commit: 7412814
---

# Story 2.3: Genesis & Amended events, content-addressed store & version axes

Status: done

<!-- Note: Validation is optional. Run validate-create-story for quality check before dev-story. -->

## Story

As the platform team,
I want every constitution change recorded as a content-addressed, lineage-chained event under explicit version axes,
so that the rules are `git blame`-able and multi-year replay stays reproducible.

> **Third implementation story of Epic 2 — the persistence + lineage + versioning substrate the interpreter runs on.** Story 2.1 delivered the constitution **data model** (5 closed SHAPE enums + `Constitution` value object + `constitution_version()` content-hash + `default_constitution_0()` seed + golden vectors). Story 2.2 made that data **executable, reproducibly** (a pure total `interpret()`, `INTERPRETER_VERSION`, the `folded==pinned` self-check, the CAS-miss-panics *contract* over an in-memory `HashMap`). Story 2.3 makes constitution change a **first-class, append-only, content-addressed FACT**: the `ConstitutionGenesis` + `ConstitutionAmended` domain events, the real `fold_constitution_from_genesis(amendments)` fold + a separate `verify_descent(genesis, amendments)` (replacing 2.2's identity fold), the **content-addressed constitution store** (`ConstitutionStorePort` + Pg adapter + migration `0004`) that wraps 2.2's panic-on-miss contract, the **three orthogonal version axes** (`reducer_version` code / `constitution_version` data / `schema_version` payload) composed as a subset check, and the **non-forgeable lineage** — `parent_constitution_hash` + a descent hash-chain walk from a **signed genesis** + the F4 temporal firewall. This is where the invariant **"all constitution state change is a `ConstitutionAmended` event"** becomes true from day one, so meta-convergence (v2) becomes *just another producer* of that event with zero kernel/interpreter/schema change. It flips the `FirstRealPortProvesMetaLoop` Epic-2 gate row to `Implemented`. Story 2.4 (`RoundOpened.PolicySlice` pin + event-sourced policy inputs) and 2.5 (admissibility validator + honest bootstrap) build on this. _[Source: epics.md#Story-2.3 lines 621–639; architecture.md D33.b lines 264–272; D33.a lines 255–262; D33.f line 285; D7 line 79; D13 line 91; v1-cut line 289.]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — this is the contract.)_

**AC1 — All constitution state change is an append-only, content-addressed `ConstitutionAmended` (plus `ConstitutionGenesis`) event; meta-convergence is later "just another producer"**
**Given** the invariant "all constitution state change is a `ConstitutionAmended` event" (plus `ConstitutionGenesis`)
**When** the constitution changes
**Then** the change is an append-only event whose bytes live in the content-addressed store, and meta-convergence can later become *just another producer* of that event with zero kernel/schema change.

_[Source: epics.md#Story-2.3 lines 629–631.]_

> **AC1 scope (story-resolved):**
> - **Two new `DomainEvent` variants** in `crates/domain/`: `ConstitutionGenesis` and `ConstitutionAmended`, PascalCase past-tense (Pattern-6 lexicon — these are the D33-mandated exception names; use them **exactly**, no `Event`/`Change`/`Update` suffix). They live in `crates/domain/src/constitution/` (the constitution is its own aggregate stream — arch line 534 "own clock"). Extend the `DomainEvent` enum (`domain/src/lib.rs:104`), its `impl CanonicalEncode for DomainEvent` (`lib.rs:140`), and add **no-op wildcard-free arms** in every existing aggregate `evolve` (comment-thread, artifact) — the exhaustive `match` (no `_`) makes the compiler enumerate each site (the Story-1.9 cross-aggregate pattern). _[architecture.md Pattern-6 lines 445–453; domain/src/lib.rs:104–160.]_
> - **Two stores, distinct roles.** (a) The **event ledger** (`events` table, 0001) — append-only, per-stream hash-chained — carries the `ConstitutionGenesis`/`ConstitutionAmended` events, flowing through the *existing* `LedgerWriterPort`/`PgLedgerWriter` (which already computes the hash chain at write time). (b) The **content-addressed constitution store** (new, migration `0004`) holds the constitution **content bytes** keyed by `constitution_version` = `sha256(canonicalize(&Constitution))`, so a referenced hash resolves to bytes. The event **records the hashes** (`new_constitution_hash`, `parent_constitution_hash`); the CAS **holds the bytes**. "Bytes live in the content-addressed store" = (b). _[epics.md line 631; architecture.md line 509 "migration 0004 — genesis + amended events, content-addressed store"; line 579 "content-addressed store keyed by hash".]_
> - **`ConstitutionAmended` post-image model.** Each amendment records the **resulting constitution's parameters** (post-image) + `parent_constitution_hash` (the pre-image content-hash). `new_constitution_hash = constitution_version(new)`. The content-address already dedups identical content; the fold verifies the parent link. (A per-parameter *delta* encoding is permitted but not required — post-image is simpler and the ACs only need lineage + content-addressing. Pick one and document it.) _[architecture.md D33.b line 270 "content-addressed amendments"; F3 line 258.]_
> - **"Just another producer" invariant.** The event type, the CAS write, and the fold must be **producer-agnostic** — nothing in the kernel/interpreter/schema may assume a specific author (no owner/admin coupling — D33.f "no implicit owner"). This story records the event through an admin-gated genesis path + a plain amendment command; v2 meta-convergence emits the **same** `ConstitutionAmended` with zero type change. This is the `FirstRealPortProvesMetaLoop` gate (Task 7). _[architecture.md v1-cut line 289; gap-analysis line 665; D33.f line 285 no-implicit-owner.]_
> - **Decimal-only, canonical, in the golden master.** New event payloads are `Decimal`/`u64`/`Hash`/enum only (D11 — float type-denied), encoded via the existing `CanonicalEncode` extern-tagged pattern (alphabetical fields for docs; the `BTreeMap` backing sorts regardless), with **golden vectors + a mutant-encoder** for each new event (byte drift fails CI). _[architecture.md Pattern-1 lines 395–412; constitution/mod.rs:106–286 encoding pattern; constitution_golden.rs mutant pattern.]_

**AC2 — Three orthogonal version axes compose as a subset check, not a cross-product**
**Given** the three orthogonal version axes (D33.b)
**When** replay runs
**Then** `reducer_version` (code, monotonic), `constitution_version` (data, declares `min_reducer_version`), and `schema_version` (payload, upcasters) compose so replay needs only `code_version ≥ min_reducer_version` (a subset check, not a cross-product).

_[Source: epics.md#Story-2.3 lines 633–635.]_

> **AC2 scope (story-resolved):**
> - **`reducer_version` = a fold-code constant, NOT a new `EventHeader` field.** Add `pub const REDUCER_VERSION: u32 = 1;` to `crates/domain/src/constitution/` — the version of the **constitution fold code**, monotonic, bumped when the fold or a SHAPE variant changes. This **mirrors the existing `application/src/projections/mod.rs:21` `REDUCER_VERSION` precedent** exactly. **Do NOT add a `reducer_version` column to `EventHeader`/`events`** — that is a kernel change that rebuilds the golden vectors of *every* event stream (massive blast radius) and is not required: the composition check is a code-constant comparison. _[architecture.md D33.b line 271; D13 line 91; projections/mod.rs:5,21 precedent; kernel/hashchain.rs:33 EventHeader unchanged.]_
> - **`constitution_version` = data axis (already built).** `constitution_version()` (mod.rs:574) is unchanged. The **aggregate/amendment declares `min_reducer_version: u32`** (the minimum fold-code version that can correctly re-fold this constitution — see Task 2). _[architecture.md D33.b line 271; mod.rs:574.]_
> - **`schema_version` = payload axis (already on `EventHeader`).** New events carry `schema_version = 1` (`kernel/hashchain.rs:35`; `events.schema_version` column). Upcaster **machinery stays deferred** ("field now, machine later", D13) — new events start at v1, so no upcaster is needed this story. Do not build the upcaster registry. _[architecture.md Pattern-5 line 440; migrations/0001 line 12 "machinery deferred".]_
> - **Composition = subset check.** A replay/fold accepts a constitution iff `REDUCER_VERSION >= constitution_state.min_reducer_version`. Formula-registry-append-only + `reducer_version`-monotonic + constitution-declares-`min_reducer_version` ⇒ no `(reducer × constitution × schema)` cross-product. Deliver a pure predicate (e.g. `fn reducer_can_replay(min_reducer_version: u32) -> bool { REDUCER_VERSION >= min_reducer_version }`) + a test: a constitution declaring `min_reducer_version > REDUCER_VERSION` is **rejected** (fail-closed, never silently downgraded); `<=` accepted. _[architecture.md D33.b line 271; cross-component note line 375.]_

**AC3 — Non-forgeable lineage: `parent_constitution_hash`, signed + Rekor-anchored genesis, descent hash-chain walk rejects a tampered/contested parent**
**Given** lineage integrity (F3, D33.a)
**When** an amendment is recorded
**Then** it carries a `parent_constitution_hash` (non-forgeable lineage), and `ConstitutionGenesis` is signed and Rekor-anchored (D7), with a descent hash-chain walk that rejects a tampered/contested parent.

_[Source: epics.md#Story-2.3 lines 637–639.]_

> **AC3 scope (story-resolved):**
> - **`parent_constitution_hash` on `ConstitutionAmended`** (F3 = "D16 self-applied"): the content-hash of the constitution this amendment descends from. Genesis has **no parent** (model as `Option<Hash> = None`, or a genesis-specific event with no parent field). Lineage is non-forgeable because the parent hash is `sha256` over the parent's canonical bytes — a forged parent would not hash-match. _[architecture.md F3 line 258; D33.a line 262.]_
> - **Descent hash-chain walk — the 🔴 gate (arch line 355, score 15).** A pure `verify_descent(genesis: &ConstitutionGenesis, amendments: &[ConstitutionAmended]) -> DescentCheck` that walks from the signed genesis forward through the `ConstitutionAmended` chain, then folds + `constitution_self_check`. **Accepts a clean chain and rejects ≥5 break kinds**, each a distinct `BreakKind` (typed enum, not a bool): **(1)** `ParentMismatch` — an amendment's `parent_constitution_hash` ≠ the prior materialized constitution's `constitution_version` (broken/tampered link); **(2)** `GenesisSignatureInvalid` — a tampered genesis (signature invalid → start-refusal); **(3)** `ContestedParent` — a fork (two amendments claiming the same parent, or a parent hash absent from the chain); **(4)** `SelfRatification` — an F4 temporal-firewall violation (an amendment that ratifies itself — see below); **(5)** `StoredHashMismatch` — a genesis/amendment whose stored `constitution_hash` ≠ `constitution_version(&materialized)` (the stored-vs-computed invariant, made explicit — do NOT rely on signature-failure to incidentally catch a tampered CAS payload). The clean chain accepts and its final fold passes `constitution_self_check` (`Match`). _[architecture.md descent-chain line 355; genesis-integrity line 365; D33.b self-check line 268; preflight 2026-07-07 raised break-kind floor 4→5 + added StoredHashMismatch.]_
> - **F4 temporal firewall — the second 🔴 gate (arch line 356, score 15).** "Round N ratifies N+1, never retroactively N; an amendment cannot ratify itself." Deliver a pure check that **rejects a self-deal** (an amendment applying to / ratified by its own round) and **passes a benign next-round amendment**. This is the constitution self-applying the D6/F4 round-open pin. _[architecture.md F4 line 259; D33.a line 259; temporal-firewall test line 356.]_
> - **Genesis signing = REAL (ed25519), verify on raw bytes.** D7 is "v1 required, not deferred" (Winston's long-term-correctness vote). Sign the genesis constitution's canonical bytes with **`ed25519-dalek` 2.2.0**; verification is on **raw stored bytes** (never re-serialize). The signing key is supplied through a **narrow `SigningKeyPort` seam** with a **deterministic test key** (do NOT invent OS-keyring/KMS custody here — that is Epic 4 Story 4-2 `secret-store-custody`; model the "installer" who runs genesis as a **non-privileged provenance tag**, D33.f no-implicit-owner). A tampered genesis (bad signature) → **start-refusal** (the system refuses to start / the walk rejects). _[architecture.md D7 line 79; line 129 "ed25519-dalek 2.2.0"; D33.f line 285 signed genesis; D24 KeyStorePort line 298 → Epic 4; D33.f no-implicit-owner.]_
> - **Rekor anchoring = event-sourced SEPARATE-FSM seam now; live network client DEFERRED (decision locked 2026-07-07).** Per arch line 364 "pre-anchor facts valid; anchor = separate FSM event", anchoring is decoupled from event append: a fact is replay-valid **before** its checkpoint is anchored. **Ship in 2.3:** an **`AnchoringPort`** trait (in `application/ports`), an **event-sourced anchoring-status fact** (the `ConstitutionGenesis`/checkpoint anchoring result recorded as an attribute/event so replay reads the *recorded receipt*, never re-calls Rekor — the `RngPort`/`NotificationPort` "record the outcome, never re-query" doctrine), a **deterministic fake adapter** + a **`PanicAnchoring`** replay adapter (D29) + the chaos test (pre-anchor fact valid; anchor failure does not invalidate). **DEFERRED (do NOT build in 2.3):** the real **Sigstore Rekor v2 network client adapter** (`adapters/anchoring`) — ships in a follow-on alongside key custody (Epic 4). The 🔴 acceptance surface (descent walk from a signed genesis) does NOT depend on a live Rekor call, so this is honest seam-first delivery matching the codebase's NotificationPort precedent. _[architecture.md D7 line 79; line 131 "Sigstore Rekor v2"; anchoring-chaos test line 364; ports/notification.rs "outcome-as-event" doctrine; testkit/panic_adapters.rs D29; user decision 2026-07-07.]_
> - **CAS-miss still panics.** The real `ConstitutionStorePort` + Pg adapter preserve 2.2's `resolve_constitution` panic-on-miss contract — a referenced hash absent from the store panics, never falls back to "current". Point lookups only (no iteration → map-order never feeds a hash). _[architecture.md D33.b line 267; constitution/mod.rs:559–567.]_

## Tasks / Subtasks

- [x] **Task 1 — `ConstitutionGenesis` + `ConstitutionAmended` events, `DomainEvent` extension, canonical encoding + golden vectors (AC1, AC3 lineage fields)**
  - [x] In `crates/domain/src/constitution/`, define the two event payload structs (`Debug, Clone, PartialEq, Eq` only — **no `serde`/`sqlx` derives**, D30). Suggested shapes (dev refines field names/order):
    ```rust
    pub struct ConstitutionGenesis {
        pub constitution_hash: Hash,     // = constitution_version(&genesis)
        pub public_key: [u8; 32],        // ed25519 verifying key (raw)
        pub signature: [u8; 64],         // ed25519 signature over canonical genesis bytes
        pub min_reducer_version: u32,    // version axis (AC2)
        // epistemic status label lives on the aggregate / provenance, NOT a privileged role (D33.f)
    }
    pub struct ConstitutionAmended {
        pub parent_constitution_hash: Hash,  // F3 non-forgeable lineage
        pub new_constitution_hash: Hash,     // = constitution_version(&new)
        pub constitution: Constitution,      // post-image params (or a delta — document choice)
        pub min_reducer_version: u32,        // version axis (AC2)
    }
    ```
  - [x] Add `CanonicalEncode` impls for both, following the **extern-tagged / private borrowed-fields helper struct** pattern already used in `constitution/mod.rs:140–286` (fields inserted alphabetically for docs; encoder `BTreeMap` sorts regardless). `[u8;32]`/`[u8;64]` encode as canonical byte arrays; `Hash` already has a `CanonicalEncode` impl (kernel).
  - [x] Extend `enum DomainEvent` (`domain/src/lib.rs:104`) with `ConstitutionGenesis(ConstitutionGenesis)` + `ConstitutionAmended(ConstitutionAmended)`; add their arms to `impl CanonicalEncode for DomainEvent` (`lib.rs:140`). Add no-op arms in every existing `evolve` (`substrate/mod.rs`, `artifact/mod.rs`) — the exhaustive no-`_` match forces the compiler to list each site (Story-1.9 pattern).
  - [x] Add the Pg-adapter event plumbing arms: `event_type_name` / `build_metadata` / `reconstruct_event` in `crates/adapters/src/pg/ledger.rs:437,469,493` for the two new variants (they flow through the existing ledger).
  - [x] Re-export the new public items from `crates/domain/src/lib.rs` (extend the `pub use crate::constitution::{ ... }` block).
  - [x] **Golden vectors + mutant encoder** for each new event: `crates/domain/tests/golden/constitution_genesis.{input,canonical.hex,sha256.hex,event_hash.hex}` and `constitution_amended.{...}`, following the `comment_golden.rs` / `constitution_golden.rs` event pattern (these wrap the `EventHeader`/hash-chain, unlike the 2.1 VO golden). A reverse-field-order **mutant** must be **rejected** by the golden (anti-vacuous, D32). _[Source: AC1; architecture.md Pattern-1/6; constitution_golden.rs:94–196.]_

- [x] **Task 2 — Constitution aggregate state + the three version axes (AC2)**
  - [x] Add the constitution **aggregate state** (the bookkeeping wrapper the module doc at `mod.rs:21–26` reserves for 2.3) holding: the materialized current `Constitution` (or its `constitution_version`), a **monotonic amendment counter** (`amendment_seq: u64`), and **`min_reducer_version: u32`**. Add `initial_state()` / `evolve(&mut state, &DomainEvent)` for the constitution aggregate (mirror `substrate/mod.rs` `CommentThreadState` shape). `evolve` on `ConstitutionGenesis` seeds; on `ConstitutionAmended` advances the counter + swaps the materialized constitution; ignores cross-aggregate events.
  - [x] Add `pub const REDUCER_VERSION: u32 = 1;` to `constitution/` (fold-code version, monotonic) with a doc comment distinguishing it from `INTERPRETER_VERSION` (policy-eval surface, 2.2) and `schema_version` (payload, `EventHeader`). **Mirror `application/src/projections/mod.rs:21`.** _[Do NOT touch `EventHeader`.]_
  - [x] Add the pure subset-check predicate `fn reducer_can_replay(min_reducer_version: u32) -> bool { REDUCER_VERSION >= min_reducer_version }` (or equivalent), and a fail-closed accept/reject at the fold entry. Unit tests: `min > REDUCER_VERSION` ⇒ rejected; `min <= REDUCER_VERSION` ⇒ accepted. _[Source: AC2; architecture.md D33.b line 271.]_

- [x] **Task 3 — Real genesis fold + descent hash-chain walk + F4 temporal firewall (AC1, AC3)**
  - [x] **Change `fold_constitution_from_genesis`** (currently zero-arg identity at `mod.rs:514`) to the signature the 2.2 module doc pre-specifies at `mod.rs:510` — **`fold_constitution_from_genesis(amendments: &[ConstitutionAmended]) -> Constitution`** (`amendments` only, **NO `genesis` parameter**; additive — 2.2 callers update). It seeds from `default_constitution_0()` and applies each amendment's post-image, returning the latest `Constitution`. The fold is **pure content-reduction**; it does NOT touch genesis signature/lineage (that is `verify_descent`'s job, next bullet) — keep content-folding and lineage-verification in separate seams. Update 2.2's self-check call sites (`mod.rs:1097`, `:1125`) + the `pc_constitution_folded_pinned` positive control (`xtask/tests/constitution_two_pole.rs:58`); fold of `[]` still yields `default_constitution_0()`, so 2.2's invariant holds. _[Preflight 2026-07-07: split fold↔verify_descent — matches `mod.rs:510`; the story's earlier `(genesis, amendments)` form mis-cited the doc and was corrected.]_
  - [x] Implement a **separate `verify_descent(genesis: &ConstitutionGenesis, amendments: &[ConstitutionAmended]) -> DescentCheck`** owning signature verification + lineage + F4, returning `enum DescentCheck { Valid, Broken(BreakKind) }`. It verifies genesis (Task 5), walks the parent chain against the five `BreakKind` arms from AC3 (`GenesisSignatureInvalid`, `StoredHashMismatch`, `ParentMismatch`, `ContestedParent`, `SelfRatification`), then calls `fold_constitution_from_genesis(amendments)` and asserts `constitution_self_check` → `Match`. This is the entry point the Task-7 meta-loop two-pole test exercises. _[Source: AC3; architecture.md line 355; preflight 2026-07-07.]_
  - [x] Implement the **F4 temporal firewall** check: reject an amendment that ratifies itself / applies to its own round (self-deal); pass a benign next-round amendment. Keep it pure (round identity is passed in, not read from a clock). _[Source: AC3; architecture.md F4 line 259; line 356.]_
  - [x] Unit tests in `constitution::tests`, **using the real seed** (`default_constitution_0()` / `reference_constitution()`, Murat's condition — never a toy): clean 2–3-amendment chain accepts + folds to the expected constitution; each of the ≥5 break kinds rejects with its specific `BreakKind`; self-deal rejected; benign next-round passes. _[Source: AC3; 2-2 Dev Note Murat's-condition precedent.]_

- [x] **Task 4 — Content-addressed store: `ConstitutionStorePort` + `PgConstitutionStore` adapter + migration 0004 + conformance (AC1)**
  - [x] Add `ConstitutionStorePort` to `crates/application/src/ports/constitution_store.rs` (register in `ports/mod.rs`, re-export from `application/src/lib.rs`). ISP-narrow: `async fn get(&self, hash: Hash) -> Result<Constitution, ConstitutionStoreError>` (**point lookup only, no iteration**) + `async fn put(&self, constitution: &Constitution) -> Result<Hash, ConstitutionStoreError>` (content-addressed: key = `constitution_version`, idempotent — putting identical content is a no-op). Typed error enum (Port-Signature Discipline D31): distinguish `Missing(Hash)` from `StorageError(String)`. **The `Missing` path is the panic-on-miss contract's typed form** — the resolver at the domain edge panics on `Missing` (never falls back to current). _[Source: AC1; architecture.md D33.b line 267; ports/ledger.rs typed-error template; ports/projection.rs store-shaped template.]_
  - [x] Add `PgConstitutionStore: ConstitutionStorePort` in `crates/adapters/src/pg/constitution_store.rs` (`pub mod` in `pg/mod.rs`, feature `pg`), holding a `PgPool`, `make_pg_constitution_store(pool)` factory, `#[async_trait]` impl. Copy the `pg/ledger.rs` structure (pool, SQLSTATE mapping). Store **canonical bytes** keyed by hex `constitution_version`; `get` re-reads stored bytes (Pattern-2 hash-once — never re-serialize to verify).
  - [x] Add **`migrations/0004_constitution.sql`** (sequential, never timestamp-prefixed): a content-addressed table (PK = `constitution_hash TEXT` (lowercase hex), `payload BYTEA` canonical bytes, plus provenance columns as needed). Follow the `0001_events.sql` header-comment + `IF NOT EXISTS` conventions. Regenerate `.sqlx/` offline data (`cargo sqlx prepare`, `SQLX_OFFLINE=true` for CI). _[Source: architecture.md line 509; migrations/0001 conventions; line 499 SQLX_OFFLINE.]_
  - [x] **Conformance (D32 — stateful port needs THREE adapters):** add a reusable conformance suite in `crates/application/src/testkit/conformance/constitution_store.rs` (mirror `conformance/ledger.rs`) run against (a) a **narrowed in-memory fake** (tagged "narrowed-contract"), (b) the **real Pg adapter via testcontainers** (`crates/adapters/tests/pg_constitution_store.rs`, mirror `pg_ledger.rs`), (c) a **fault adapter**. Required adversarial scenario: **CAS miss → `Missing`** (and the domain resolver panics on it). The suite is itself mutation-tested. _[Source: architecture.md D32 lines 238–242; conformance/ledger.rs; adapters/tests/pg_ledger.rs.]_

- [x] **Task 5 — Genesis signing (real ed25519) + `SigningKeyPort` seam + verify-on-raw-bytes + start-refusal-on-tamper (AC3)**
  - [x] Add `ed25519-dalek = "2.2.0"` as a workspace dependency; use it in the **adapter/edge** only (signing is I/O-adjacent — keep the domain pure). Add a narrow **`SigningKeyPort`** (`application/ports`) exposing `sign(canonical_bytes) -> Signature` + a verifying key; back it with a **deterministic in-memory test key** adapter now. **Do NOT build OS-keyring/KMS custody** — that is Epic 4 Story `4-2-secret-store-custody`; add a doc pointer. _[Source: AC3; architecture.md D7 line 129; D24 KeyStorePort line 298 → Epic 4.]_
  - [x] **Signed preimage = `canonicalize(&Constitution)` — the genesis constitution's VO bytes, full stop** (NOT the `ConstitutionGenesis` event, which carries its own `signature` and is therefore unsignable). Sign at genesis-creation time; store `public_key` + `signature` on `ConstitutionGenesis` *alongside* the signed content hash. Edge verification ordering: (1) re-read the CAS **raw stored bytes** (Pattern-2 hash-once — never re-serialize to verify); (2) `sha256` them and assert `== constitution_hash`; (3) `ed25519_dalek::VerifyingKey::verify_strict` over those same raw bytes with `public_key`. Keep crate usage at the edge — the domain descent-walk receives an already-verified boolean / small verify seam. A bad signature → `BreakKind::GenesisSignatureInvalid` (**start-refusal**). _[Source: AC3; architecture.md D7 line 79 "verification on raw bytes"; preflight 2026-07-07 pinned the signed preimage + verify-then-hash ordering.]_
  - [x] Unit/adapter tests: valid genesis signature verifies; one-byte tamper of the genesis payload → verification fails → start-refusal. Positive control `pc_constitution_genesis_tamper_refused` in `xtask verify`.

- [x] **Task 6 — Anchoring seam (event-sourced separate FSM) + fake/panic adapters (AC3) — live Rekor client DEFERRED (decision locked)**
  - [x] Add **`AnchoringPort`** (`application/ports/anchoring.rs`): `async fn anchor(&self, checkpoint: Hash) -> Result<AnchorReceipt, AnchoringError>`. The **result (`AnchorReceipt`) is recorded as an event-sourced fact** (a `ConstitutionAnchored`-style attribute/event) so replay reads the recorded receipt and **never re-calls Rekor** (the `RngPort`/`NotificationPort` outcome-as-event doctrine). Anchoring is a **separate FSM** — a genesis/checkpoint fact is replay-valid *before* it is anchored. _[Source: AC3; architecture.md line 364; ports/notification.rs doctrine.]_
  - [x] Adapters: a **deterministic fake** anchoring adapter (returns a canned receipt) for tests + a **`PanicAnchoring`** replay adapter in `testkit/panic_adapters.rs` (every method panics — replay must never dial out). _[Source: architecture.md D29; testkit/panic_adapters.rs.]_
  - [x] Chaos test (arch line 364, score 9 🟡) against the fake: **pre-anchor facts valid; anchor failure does not invalidate the fact**; replay uses the recorded receipt.
  - [x] **DO NOT build the real Sigstore Rekor v2 network client** (`crates/adapters/src/anchoring/` live client) in this story — deferred to a follow-on alongside key custody (Epic 4). Add a `// TODO(post-2.3 / Epic 4): real Rekor v2 client` marker at the port. _[Decision locked 2026-07-07: seam + event-sourced fact now, live client later.]_

- [x] **Task 7 — Flip `FirstRealPortProvesMetaLoop` gate + two-pole tests + positive controls (AC1, AC3)**
  - [x] In `xtask/src/gates/mod.rs` REGISTRY, flip `GateId::FirstRealPortProvesMetaLoop` (line 154) from `Pending`/`Suite(None)` to `Implemented`/`Suite(Some(MutationEvidence { two_pole_test: "constitution_meta_loop_two_pole_rejects_mutant" }))`. **Leave `ConstitutionAdmissibilityValidator` + `ConstitutionPolicyInputSourced` `Pending`** (2.5 / 2.4). **Do NOT touch `COMPLETED_THROUGH_EPIC` (=1)** — Epic 2 is not closing out. **Gate-honesty note (preflight 2026-07-07):** this row asserts **structural** producer-agnosticism (no owner/role coupling in the event type) now; **behavioral** producer-parity (real meta-convergence emitting the same event) is untestable until v2 and is NOT implied by flipping the row. _[Source: xtask/src/gates/mod.rs:154; 2-2 Dev Note #8–9.]_
  - [x] Create `xtask/tests/constitution_lineage_two_pole.rs` with **default-on** `#[test]` fns whose names **exactly** match the `MutationEvidence` strings — cover the 🔴 gates + the meta-loop: `constitution_descent_chain_two_pole_rejects_mutant` (GREEN clean chain valid, RED broken-link/tampered-parent rejected), `constitution_temporal_firewall_two_pole_rejects_mutant` (GREEN benign next-round, RED self-deal), `constitution_meta_loop_two_pole_rejects_mutant` (GREEN amendment produced through any producer folds + content-addresses; RED mutant that couples the event to a privileged producer / drops the parent hash is rejected). Copy `xtask/tests/constitution_two_pole.rs` structure. _[Source: architecture.md lines 355–356; gate discoverability xtask/src/gates/mod.rs:132.]_
  - [x] Add positive controls (`pc_*`, inverted-assertion) to `xtask/src/main.rs` wired into the `verify` run-list **and** `run_meta_guard` marker list: `pc_constitution_descent_chain`, `pc_constitution_temporal_firewall`, `pc_constitution_cas_miss_panics` (extend/reuse 2.2's), `pc_constitution_genesis_tamper_refused`, `pc_constitution_reducer_subset_check`. _[Source: xtask/src/main.rs verify + run_meta_guard; 2-2 Task 5.]_

- [x] **Task 8 — ATDD red-phase scaffold (P1, per convention)**
  - [x] Story 2.3 is **ATDD-required P1** (`sprint-status.yaml:190`). Add `crates/domain/tests/constitution_lineage_atdd_red.rs` gated `#![cfg(feature = "atdd_red")]` (feature already in `domain/Cargo.toml`) covering the P1 scenarios (descent chain, temporal firewall, version-axis subset check) — **RED before impl**. After green, lift the bodies into `constitution::tests` (`use super::*;`) and **delete the scaffold** (memory `ideapot-rust-atdd-redphase-convention`). Write the event/fold **shapes first, then the ATDD** (Epic-1 retro: finalize ATDD after core shapes stable). Note: `atdd_red` tests are invisible to the gate scanner — the **real two-pole tests (Task 7) must be default-on**. _[Source: sprint-status.yaml:190; memory convention; epic-1-retro §4–5.]_

- [x] **Task 9 — Full verification sweep**
  - [x] `cargo test -p ideapot-domain`, `cargo test -p ideapot-application`, `cargo test --workspace` (incl. Pg testcontainers for the new store — or confirm ignored-without-docker parity with `pg_ledger.rs`), `cargo test -p xtask`.
  - [x] `cargo xtask verify` — all gates + the new `pc_*` positive controls green; **watermark untouched** (`COMPLETED_THROUGH_EPIC == 1`); `FirstRealPortProvesMetaLoop` now Implemented with a discoverable two-pole test.
  - [x] `cargo build -p ideapot-web --features web --target wasm32-unknown-unknown` (**Guard B** — the new port/adapter/`ed25519`/Pg code must stay behind the ssr/`pg` feature gates and NOT reach the wasm `web` build). _[Epic-1 retro: compile wasm on every change.]_
  - [x] `cargo clippy --workspace -- -D warnings` (the real CI invocation), `cargo fmt --check` clean on touched files. `SQLX_OFFLINE=true` `.sqlx/` regenerated + checked in.


### Review Findings

- [x] [Review][Patch] Genesis signature seam and production start-refusal wiring — Resolution: run ed25519 `verify_strict` at the edge/application layer over raw CAS bytes, pass a `VerifiedGenesis`/verified newtype into the pure domain descent walk, and wire the verifier into startup/replay so tampered genesis causes real start-refusal. Current defect: `verify_descent` calls magic-byte `genesis_signature_claim_is_valid` (`crates/domain/src/constitution/mod.rs:642`, `:684`) instead of the real verifier in `crates/adapters/src/signing_key.rs:37-60`.
- [x] [Review][Patch] F4 temporal firewall integration and round-axis scope — Resolution: keep the `ConstitutionAmended` event schema unchanged, add round-aware verifier inputs/API, and make the descent/firewall path reject same-round/past-round amendments. Current defect: `temporal_firewall_allows` (`crates/domain/src/constitution/mod.rs:680`) is standalone and `BreakKind::SelfRatification` currently means `parent_constitution_hash == new_constitution_hash`, not round self-deal.
- [x] [Review][Patch] FirstRealPortProvesMetaLoop evidence strategy — Resolution: keep the gate `Implemented` only after adding substantive constitution meta-loop evidence that exercises `ConstitutionAmended` producer-agnosticism/content-addressing. Current defect: the discoverable test in `crates/adapters/tests/anchoring.rs:49` only proves deterministic anchoring request recording while the gate is flipped in `xtask/src/gates/mod.rs:154`.
- [x] [Review][Patch] CAS/ledger materialization source and corruption semantics — Resolution: decode/materialize from the hash-verified canonical payload bytes as the source of truth, with JSON metadata remaining non-authoritative. Current defect: `PgConstitutionStore::get` verifies `payload` (`crates/adapters/src/pg/constitution_store.rs:53-58`) but returns a `Constitution` decoded from unauthenticated `metadata JSONB` (`:61-68`), and `pg/ledger.rs` uses the same parallel reconstruction pattern.
- [x] [Review][Patch] Contested parent duplicate semantics — Resolution: keep `ContestedParent` as "always fork"; document and test that duplicate/re-affirmation amendments are invalid in a descent chain and must be blocked by idempotency before this verifier. Current behavior is at `crates/domain/src/constitution/mod.rs:657-658`.
- [x] [Review][Patch] Use `VerifyingKey::verify_strict` for genesis signatures, not plain `verify` [crates/adapters/src/signing_key.rs:45]
- [x] [Review][Patch] Enforce `reducer_can_replay` / running-max `min_reducer_version` at the fold/descent entry [crates/domain/src/constitution/mod.rs:402]
- [x] [Review][Patch] Add missing Task-7 descent/temporal two-pole tests and the four missing `pc_*` positive controls [xtask/src/main.rs]
- [x] [Review][Patch] Reorder `verify_descent` break checks so hash tamper/link mismatch is not masked by `SelfRatification` [crates/domain/src/constitution/mod.rs:654]
- [x] [Review][Patch] Use checked increment for `ConstitutionState::amendment_seq` [crates/domain/src/constitution/mod.rs:157]
- [x] [Review][Patch] Feature-gate `adapters::signing_key` and `adapters::anchoring`, making `ed25519-dalek` unreachable unless the server/adapter feature is enabled [crates/adapters/src/lib.rs:691]
- [x] [Review][Patch] Tighten migration hash constraint to lowercase hex, not only length 64 [migrations/0004_constitution.sql:16]
- [x] [Review][Patch] Add mandated TODO markers for deferred Rekor client and Epic 4 key custody [crates/application/src/ports/anchoring.rs]
- [x] [Review][Patch] Move `PanicAnchoring` to the testkit panic-adapter seam required by the story [crates/adapters/src/anchoring.rs]
- [x] [Review][Patch] Add mutation evidence proving the `ConstitutionStorePort` conformance suite catches mutant adapters [crates/application/src/testkit/conformance/constitution_store.rs]
- [x] [Review][Patch] Add non-default constitution round-trip coverage to the CAS conformance suite [crates/application/src/testkit/conformance/constitution_store.rs]
- [x] [Review][Patch] Bound decoded anchor receipt hex length to avoid unbounded receipt reconstruction [crates/adapters/src/pg/ledger.rs]

## Dev Notes

### Disaster-prevention flags (read before coding)

1. **DO NOT reinvent 2.1/2.2 — extend the exact seams.** `constitution_version()` (mod.rs:574), `constitution_self_check()`/`SelfCheck` (mod.rs:534), `resolve_constitution()` panic contract (mod.rs:560), `INTERPRETER_VERSION` (mod.rs:295), `default_constitution_0()`/`reference_constitution*()` fixtures, the `CanonicalEncode` extern-tagged pattern, the SHAPE enums + `Constitution` VO — **all already exist and must be reused verbatim.** The module doc at `mod.rs:21–26` is literally this story's charter: *"Story 2.3 adds the aggregate wrapper, the content-addressed store, and the monotonic version axes around this value object."* _[Source: constitution/mod.rs:21–26, 295, 534, 560, 574; lib.rs re-exports.]_

2. **`reducer_version` is a fold-code CONSTANT, not an `EventHeader` field.** The single biggest blast-radius trap. Adding a `reducer_version` column to `EventHeader`/`events` rebuilds the golden vectors + hash-chain preimage of **every event stream in the workspace** (comment, artifact, …) and breaks Story 1.2's frozen goldens. **Do not.** Add `pub const REDUCER_VERSION: u32 = 1` in `constitution/`, exactly mirroring `application/src/projections/mod.rs:21`. The composition check is a code-constant comparison, not a stored field. _[Source: architecture.md D33.b line 271; projections/mod.rs:21; kernel/hashchain.rs:33.]_

3. **The `Constitution` VO stays pure — bookkeeping goes on the NEW aggregate state, never on the VO.** `Constitution` (mod.rs:97) has no version/counter/lineage fields *by design* (mod.rs:94–96) — two constitutions with identical params must hash identically regardless of history (content-hash, not a counter). Put `amendment_seq`, `min_reducer_version`, materialized-current on the **aggregate state** (Task 2), not on `Constitution`. Adding a field to `Constitution` changes `constitution_version` and breaks the 2.1 golden (`9ace9ad5…`). _[Source: constitution/mod.rs:94–104; 2.1 golden `reference_constitution_sha256()`.]_

4. **Two stores, do not conflate.** The **event ledger** (0001, hash-chained, via existing `LedgerWriterPort`/`PgLedgerWriter`) carries the *events*; the **content-addressed constitution store** (new, 0004, `ConstitutionStorePort`) holds the *constitution content bytes* keyed by `constitution_version`. The event records hashes; the CAS holds bytes. Do not try to store constitution bytes in the events table, and do not hash-chain the CAS. _[Source: AC1 scope; architecture.md line 509, 579.]_

5. **Genesis fold signature change is ADDITIVE but touches 2.2 call sites.** Changing `fold_constitution_from_genesis()` → `fold_constitution_from_genesis(amendments: &[ConstitutionAmended])` (**NO `genesis` param** — match `mod.rs:510`) updates 2.2's self-check tests (`mod.rs:1097`, `:1125`) and `pc_constitution_folded_pinned` (`xtask/tests/constitution_two_pole.rs:58`). Fold of an empty amendment list must still yield `default_constitution_0()` so 2.2's invariant holds. **Signature/lineage live in a separate `verify_descent(genesis, amendments)` — keep content-folding and lineage-verification in separate seams** (preflight 2026-07-07). Grep every `fold_constitution_from_genesis(` call site (3 files: `mod.rs`, `lib.rs`, `constitution_two_pole.rs`) before changing the signature. _[Source: constitution/mod.rs:504–516; 2-2 File List.]_

6. **CAS-miss panics; self-check poisons; signature-invalid refuses-start — three DISTINCT fail-closed mechanisms, do not merge.** (a) CAS miss ⇒ `panic!` (never "current", D33.b line 267). (b) `folded != pinned` ⇒ `SelfCheck::Poison` value the *caller* halts on (pure, no panic). (c) invalid genesis signature ⇒ `DescentCheck::Broken(GenesisSignatureInvalid)` ⇒ start-refusal. Keeping them distinct is what makes "silent drift" and "fall back to current" *unrepresentable*. _[Source: architecture.md D33.b 267–268; D7 79; 2-2 Dev Note #6.]_

7. **Signing is REAL but key CUSTODY is Epic 4.** Sign genesis canonical bytes with real `ed25519-dalek` (D7 v1-required), verify on raw bytes — but the **key source** is a narrow `SigningKeyPort` with a deterministic test key. OS-keyring/KMS/`KeyStorePort` custody + rotation is Story `4-2-secret-store-custody`. Do not build custody here; add a `// TODO(4-2)` pointer. Model the genesis "installer" as a **non-privileged provenance tag** — **no owner/admin role anywhere** (D33.f). _[Source: architecture.md D7 129; D24 298; D33.f 285; sprint-status 4-2.]_

8. **Anchoring is a SEPARATE FSM, event-sourced; replay never dials Rekor.** A genesis/checkpoint fact is replay-valid *before* it is anchored (arch line 364). Record the anchor **receipt as a fact**; replay reads the recorded receipt (the `RngPort`/`NotificationPort` "record the outcome, never re-query the port" doctrine). Guard the replay path with `PanicAnchoring`. The 🔴 descent-walk acceptance does **not** depend on a live Rekor call — so the real network client's depth is the flaggable piece (OPEN QUESTION). _[Source: architecture.md 364, 79; ports/notification.rs; testkit/panic_adapters.rs.]_

9. **Two-pole gate tests live in `xtask/tests/` and must be DEFAULT-ON.** The scanner (`TWO_POLE_TEST_SEARCH_PATHS = ["xtask/tests","xtask/src/gates","crates/adapters/tests"]`) only discovers default-on `#[test]` fns — `#[cfg(atdd_red)]`-gated / `#[ignore]`d tests are invisible. The `MutationEvidence::two_pole_test` string must **exactly** match the fn name or `check_port_mutation_evidence` reds via `UndiscoverableTest`. Flip the registry row and add the discoverable test **in the same PR**. _[Source: xtask/src/gates/mod.rs:132, 224–297, 348; 2-2 Dev Note #7–8.]_

10. **`FirstRealPortProvesMetaLoop` is THIS story's gate — but flipping ANY row to `Implemented` is enforced immediately.** `check_port_mutation_evidence` iterates every `Implemented` Port row regardless of epic. The moment you set `Implemented`, the named two-pole test must exist and be discoverable. `check_epic_complete` only forces rows ≤ watermark (1), so leaving `ConstitutionAdmissibilityValidator`/`ConstitutionPolicyInputSourced` `Pending` is correct and green. _[Source: xtask/src/gates/mod.rs:154–158, 224–297.]_

11. **Guard B / wasm-clean is now at RISK — this is the first Epic-2 story with adapters.** 2.1/2.2 were pure-domain (trivially wasm-clean). 2.3 adds `application` ports, `adapters/pg`, `ed25519-dalek`, and the anchoring client — all of which **must stay in the ssr/`pg`/server feature tree and never link into `wasm32-unknown-unknown`**. Compile the wasm target explicitly (Task 9). Adapters must depend on `application` ports, **never `domain` directly** (Guard A). _[Source: architecture.md Pattern-5 line 437; AR-4 line 571; epic-1-retro §4.]_

12. **Decimal-only, no float, canonical everywhere.** New event payloads and any hashed struct are `Decimal`/`u64`/`Hash`/`[u8;N]`/enum only. The `run_domain_f64_check` grep gate + clippy deny-set enforce this. Signature/key bytes are fixed `[u8;N]` arrays (not float). _[Source: architecture.md D11 87; Pattern-0 386; clippy.toml.]_

13. **Commit message key:** `2-3-genesis-amended-events-content-addressed-store-version-axes`. Co-author trailer per repo convention. Baseline = `7412814` (2.2 done; tree clean). _[Source: 2-2 Dev Note #13; git log.]_

14. **Golden vectors for the new EVENTS wrap the `EventHeader`/hash-chain** (unlike 2.1's bare-VO golden). Copy `comment_golden.rs`/`canonical_golden.rs` event pattern, not `constitution_golden.rs`'s VO pattern. Note: `cargo xtask regen-golden` is **hardcoded to `comment_added`** (deferred-work.md) — the new constitution-event goldens are hand-maintained; generate the hex once, commit, and let the mutant-encoder prove they catch drift. _[Source: deferred-work.md golden-regen gap; comment_golden.rs; constitution_golden.rs:94.]_

### Preflight resolution (2026-07-07) — Code Review Crew

Long-term-correctness preflight resolved the following before dev (issues raised in story creation; verified against baseline `7412814`):

1. **Fold↔verify_descent seam split (🔴 resolved — user decision 2026-07-07).** Task 3 originally specified `fold_constitution_from_genesis(genesis, amendments)` and **mis-cited** the 2.2 doc at `mod.rs:510`, which actually pre-specifies `fold_constitution_from_genesis(amendments)` (no `genesis`). **Decision: match the doc.** Fold takes `amendments` only and seeds from `default_constitution_0()`; a separate `verify_descent(genesis, amendments)` owns signature + lineage + F4 + the final self-check. Content-folding and lineage-verification stay in separate seams. The 3 call sites (`mod.rs:1097`, `:1125`, `xtask/tests/constitution_two_pole.rs:58`) update trivially; 2.2's fold-of-empty invariant holds. Reflected in AC3, Task 3, Flag #5.
2. **Signed preimage pinned (🔴 resolved).** The signed bytes are `canonicalize(&Constitution)` (the VO), NOT the `ConstitutionGenesis` event (unsignable — it carries its own `signature`). Verify ordering: re-read CAS raw bytes → `sha256` == `constitution_hash` → `verify_strict`. Reflected in Task 5.
3. **Break-kind floor 4 → 5; `StoredHashMismatch` added (🟡 resolved).** The stored-vs-computed hash invariant is now an explicit `BreakKind`, not an incidental signature-failure side effect. Reflected in AC3 + Task 3.
4. **`sqlx` 0.9 → 0.8 (🟡 resolved).** Matches `Cargo.toml:59`; no dep bump in this story.
5. **Chain-monotonicity of `min_reducer_version` (🟢 documented).** The fold-entry gate is per-amendment; `verify_descent` takes the **running max** of `min_reducer_version` across the chain and documents it. Full enforcement (reject a mid-chain downgrade) is **Story 2.5's** job — out of scope here (the fold stays total on out-of-domain input).
6. **Guard B as a gate, not a habit (🟢 deferred-work).** First Epic-2 story with adapters (`sqlx`+`postgres`, `ed25519-dalek`) that must not reach wasm. Task 9 compiles `wasm32-unknown-unknown`, but no CI gate *enforces* non-reachability yet. Filed for a follow-up: add a lint/matrix that fails the moment an adapter crate becomes reachable from the wasm target.
7. **`FirstRealPortProvesMetaLoop` honesty (🟢 annotated).** The flipped gate asserts *structural* producer-agnosticism now; *behavioral* producer-parity is untestable until v2. Annotated in Task 7.

**Verified-clean (no change needed):** frozen seed `9ace9ad5bbe8132b30b745e0c84d674a69ec5f59c1e587484d98ec96651c2dad` matches `crates/domain/tests/golden/constitution.sha256.hex`; `ed25519-dalek` is genuinely a new dep (no prior usage); `migrations/0004` is the correct next slot (0001–0003 exist); `Constitution` VO purity + `EventHeader.schema_version` unchanged; baseline `7412814` is HEAD.

### Architecture compliance

- **Dependency rule:** `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`. Events + fold + descent walk stay in `domain/constitution` (kernel-only deps). `ConstitutionStorePort`/`AnchoringPort`/`SigningKeyPort` go in `application/ports`. Pg + anchoring + signing adapters go in `adapters` (depend on `application` ports, **never `domain`** — Guard A). `ed25519-dalek` is used at the adapter/edge, not in domain. _[Source: architecture.md AR-4 line 571.]_
- **Guard A / Guard B:** no adapters→domain edge; wasm `web` links neither `adapters` nor `application` — verify `wasm32-unknown-unknown` builds clean with the new infra behind feature gates. _[Source: architecture.md Pattern-5 437.]_
- **Pattern-0 (domain purity):** domain fold/walk use only kernel types + `HashMap`/`Vec` (point lookups). No I/O, serde_json, float, time, rand in domain. _[Source: clippy.toml; domain/src/lib.rs deny-set.]_
- **Pattern-1 (canonical serialization) + Pattern-2 (hash-once):** new events encoded via `CanonicalEncode`; CAS stores canonical bytes and verifies by re-reading (never re-serialize); upcasters (deferred) would apply only post-verification in-memory. _[Source: architecture.md 395–419.]_
- **Pattern-6 (lexicon):** `ConstitutionGenesis`/`ConstitutionAmended` — the D33-mandated exact names (PascalCase past-tense, no suffix). _[Source: architecture.md 445–453; D33 289.]_
- **D6/D7/D13/D16/D30/D31/D32/D33/D33.a/D33.b/D33.f:** round-open pin self-applied (F4), tamper-evidence (signed+anchored genesis), schema-version + reducer-version axes, epistemic conservation (F3 lineage), functional-core purity, port-signature typed outcomes, port conformance (3 adapters + mutation), constitution-as-data, substrate fixed-point F1–F5, deterministic interpreter/replay, honest bootstrap (no implicit owner). This story realizes the persistence/lineage/versioning slice of D33.b + the F3/F4 slice of D33.a + the signed-genesis slice of D33.f/D7. _[Source: architecture.md 77–97, 246–289.]_

### Library / framework requirements

- **`rust_decimal::Decimal`** — re-exported from `kernel`; all policy numerics. No float. _[kernel/lib.rs.]_
- **`sha2`** (kernel `sha256`) — content-addressing (`constitution_version`) + hash-chain; **reuse, do not add blake3** (SHA-256 is the frozen Pattern-1 choice + already in code). _[architecture.md Pattern-1 410; kernel deps.]_
- **`ed25519-dalek = "2.2.0"`** — **NEW workspace dep**, genesis signing (D7). Used at the adapter/edge only. Verify on raw bytes (`verify_strict`). _[architecture.md 129.]_
- **`sqlx` 0.8 (feature `pg`) + PostgreSQL 18** — the constitution store adapter + migration 0004; `SQLX_OFFLINE` + checked-in `.sqlx/`. testcontainers for the real-adapter conformance. _(Preflight 2026-07-07: corrected 0.9→0.8 to match `Cargo.toml:59`; do NOT bump the dep in this story.)_ _[architecture.md 236, 499; adapters/tests/pg_ledger.rs.]_
- **Sigstore Rekor v2** — external transparency log for anchoring (`adapters/anchoring`), depth per OPEN QUESTION. `async_trait` for the async port impls. _[architecture.md 131.]_
- **`std::panic::catch_unwind`** — tests/PCs asserting CAS-miss panic (as `determinism_two_pole.rs`). _[xtask/tests/determinism_two_pole.rs.]_

### File structure requirements

**Modified files:**
- `crates/domain/src/constitution/mod.rs` — `ConstitutionGenesis`/`ConstitutionAmended` structs + `CanonicalEncode` impls; constitution aggregate state + `initial_state`/`evolve`; `REDUCER_VERSION`; `reducer_can_replay`; real `fold_constitution_from_genesis(amendments)` + `verify_descent(genesis, amendments)` + `DescentCheck`/`BreakKind`; F4 temporal-firewall check; new unit tests.
- `crates/domain/src/lib.rs` — extend `DomainEvent` enum + `impl CanonicalEncode for DomainEvent` + evolve no-op arms + constitution re-export block.
- `crates/domain/src/substrate/mod.rs`, `crates/domain/src/artifact/mod.rs` — no-op `evolve` arms for the two new events.
- `crates/adapters/src/pg/ledger.rs` — `event_type_name`/`build_metadata`/`reconstruct_event` arms for the two new events.
- `crates/adapters/src/pg/mod.rs` — `pub mod constitution_store;`.
- `crates/application/src/ports/mod.rs` + `crates/application/src/lib.rs` — register/re-export `ConstitutionStorePort`, `AnchoringPort`, `SigningKeyPort`.
- `xtask/src/gates/mod.rs` — flip `FirstRealPortProvesMetaLoop` → `Implemented` + `MutationEvidence`. **Leave the other two Epic-2 rows Pending. Do NOT touch `COMPLETED_THROUGH_EPIC`.**
- `xtask/src/main.rs` — new `pc_*` positive controls wired into `verify` + `run_meta_guard`; update `pc_constitution_folded_pinned` for the new fold signature.
- Root `Cargo.toml` (workspace) — add `ed25519-dalek`, `async-trait` (if not present) to workspace deps.

**New files:**
- `crates/application/src/ports/constitution_store.rs`, `.../ports/anchoring.rs`, `.../ports/signing_key.rs` — the three port traits.
- `crates/adapters/src/pg/constitution_store.rs` — `PgConstitutionStore`.
- `crates/adapters/src/anchoring/` — a **deterministic fake** anchoring adapter only (the live Rekor v2 network client is DEFERRED — decision locked 2026-07-07).
- `crates/application/src/testkit/conformance/constitution_store.rs` — reusable conformance suite.
- `crates/application/src/testkit/panic_adapters.rs` — add `PanicAnchoring` (extend the existing file).
- `crates/adapters/tests/pg_constitution_store.rs` — real-adapter (testcontainers) conformance.
- `migrations/0004_constitution.sql` — content-addressed constitution store DDL.
- `crates/domain/tests/golden/constitution_genesis.{input,canonical.hex,sha256.hex,event_hash.hex}` + `constitution_amended.{...}` + a golden test harness (mirror `comment_golden.rs`).
- `xtask/tests/constitution_lineage_two_pole.rs` — three default-on two-pole tests.
- `crates/domain/tests/constitution_lineage_atdd_red.rs` — `#![cfg(feature = "atdd_red")]` scaffold (deleted after green lift).

**Unchanged (per scope — do NOT create/modify):**
- `crates/kernel/` — **do NOT add `reducer_version` to `EventHeader`** (Flag #2). Reuse `Decimal`/`Hash`/`sha256`/`CanonicalEncode` as-is.
- `crates/web/`, `crates/server/`, `crates/daemon/` — no UI (substrate epic). `cli` gets `anchor`/`verify-chain` only if the OPEN QUESTION greenlights the real client this story; otherwise defer.
- 2.4/2.5 surfaces: `PolicySlice`/`RoundOpened` (→2.4), admissibility validator + honest-bootstrap provisional-mode + parameter-domain validation (→2.5), OS-keyring/KMS key custody (→4-2).
- `crates/domain/src/constitution/mod.rs` `Constitution` VO fields — unchanged (Flag #3).

### Testing requirements

**Tier 1 — Unit (in `constitution::tests`, real seed / Murat's condition):**
- Fold: `fold_constitution_from_genesis(&[])` ⇒ `default_constitution_0()`; a 2–3-amendment clean chain folds to the expected constitution; `constitution_self_check(&folded, pinned)` ⇒ `Match`.
- Descent walk (`verify_descent`): clean chain ⇒ `Valid`; each of ≥5 break kinds ⇒ the specific `BreakKind` (`GenesisSignatureInvalid`, `StoredHashMismatch`, `ParentMismatch`, `ContestedParent`, `SelfRatification`).
- Temporal firewall (F4): self-deal ⇒ rejected; benign next-round ⇒ passes.
- Version axes: `min_reducer_version > REDUCER_VERSION` ⇒ rejected; `<=` ⇒ accepted; `REDUCER_VERSION`/`INTERPRETER_VERSION`/`schema_version` are distinct and referenced.
- CanonicalEncode determinism: each new event encodes byte-identically across ≥2 calls; field-order-independence holds (BTreeMap backing).

**Tier 2 — Golden (in `crates/domain/tests/`):**
- `constitution_genesis` / `constitution_amended` canonical-bytes + event-hash goldens; a reverse-field-order mutant is **rejected** (anti-vacuous).

**Tier 3 — Port conformance (D32, in `testkit/conformance` + `adapters/tests`):**
- `ConstitutionStorePort` suite run against in-memory fake + real Pg (testcontainers) + fault adapter; **CAS-miss ⇒ `Missing` ⇒ domain resolver panics**; put-idempotency (same content ⇒ same hash, no dup). Suite is mutation-tested.
- Signing: valid signature verifies; one-byte genesis tamper ⇒ verification fails ⇒ start-refusal.
- Anchoring: pre-anchor fact valid; anchor failure does not invalidate the fact; replay uses recorded receipt (`PanicAnchoring` proves replay never dials out).

**Tier 4 — Gate two-pole (in `xtask/tests/`, default-on, discoverable):**
- `constitution_descent_chain_two_pole_rejects_mutant`, `constitution_temporal_firewall_two_pole_rejects_mutant`, `constitution_meta_loop_two_pole_rejects_mutant` — each GREEN (real) + RED (mutant) pole.

**Tier 5 — Positive controls (in `xtask/src/main.rs`, inverted-assertion, meta-guarded):**
- `pc_constitution_descent_chain`, `pc_constitution_temporal_firewall`, `pc_constitution_genesis_tamper_refused`, `pc_constitution_reducer_subset_check`, `pc_constitution_cas_miss_panics`.

**ATDD red-phase (Task 8, P1):** `constitution_lineage_atdd_red.rs` gated by `atdd_red` — RED before impl, lifted to `constitution::tests` after green.

**Always-run verifications:**
- `cargo test -p ideapot-domain`, `-p ideapot-application`, `--workspace`, `-p xtask`.
- `cargo xtask verify` (all gates + new PCs green; `FirstRealPortProvesMetaLoop` Implemented; **watermark == 1 untouched**).
- `cargo build -p ideapot-web --features web --target wasm32-unknown-unknown` (Guard B — new infra must not link).
- `cargo build -p ideapot-server --features server` (adapters compile).
- `cargo clippy --workspace -- -D warnings`, `cargo fmt --check`, `SQLX_OFFLINE=true` `.sqlx/` regenerated.

### Previous-story intelligence (Story 2.1 + 2.2 + Epic 1 retro)

- **2.1 + 2.2 built the exact substrate 2.3 persists + version-controls.** Reuse `constitution_version()`, `default_constitution_0()`, `reference_constitution*()` (lib.rs:418–432), `constitution_self_check`, `SelfCheck`, `resolve_constitution` panic contract, `INTERPRETER_VERSION`, the `CanonicalEncode` extern-tagged pattern — verbatim. The 2.1 seed sha256 is frozen at `9ace9ad5bbe8132b30b745e0c84d674a69ec5f59c1e587484d98ec96651c2dad` — do not perturb `Constitution` (Flag #3). _[Source: 2-1/2-2 File Lists; constitution/mod.rs; lib.rs:418–432.]_
- **2.2 explicitly pre-wired 2.3's signature change.** The fold doc (mod.rs:504–513) and the `resolve_constitution` doc (mod.rs:551–554) name 2.3's exact deliverables: real `fold_constitution_from_genesis(amendments)`, the real `ConstitutionStorePort` + Pg adapter around the panic-on-miss contract. Follow those doc-comments. _[Source: constitution/mod.rs:504–567.]_
- **2.1/2.2 deferrals that are NOT 2.3:** parameter-domain validation (negative weights, threshold ∉ (0,1], `active_window_ms >= backstop_window_ms`, `participants > electorate`) → **Story 2.5** (admissibility). 2.3's fold/walk must be **total even on out-of-domain inputs** — do not add validation here. _[Source: deferred-work.md 167–178; epics.md#Story-2.5.]_
- **2.2's checked-arithmetic degenerate outcomes** (overflow→`ZERO`/`QuorumUnmet`) are intentional and additive-boundary-preserving — do not reopen or add a new outcome variant. _[Source: 2-2 review 2026-07-06.]_
- **Baseline `7412814` is clean** (2.2 done; watermark=1; clippy/fmt green). Any new failure is attributable to this story (verify via `git stash`). _[Source: git log; 321ec0a watermark+clippy fix.]_
- **Epic-1 retro:** domain-purity lints catch regressions early; **compile wasm on every change** (now load-bearing — first Epic-2 adapters, Flag #11); finalize ATDD schemas only after core shapes stable (write events/fold first, ATDD second). Implement the **Postgres adapter + Pg byte-identity in the conformance suite** (an open Epic-1 action item this story advances for the constitution store). _[Source: epic-1-retro-2026-07-03.md §4–5; sprint-status action_items.]_

### Git intelligence (recent commits)

- `7412814 2-2-deterministic-total-interpreter-the-folded-pinned-self-check` — **baseline.** The interpreter + self-check + CAS-miss contract this story persists/version-controls. Public API: `INTERPRETER_VERSION`, `PolicyContext`, `PolicyOutcome`, `interpret()`, `fold_constitution_from_genesis()` (zero-arg — 2.3 changes it), `SelfCheck`, `constitution_self_check()`, `resolve_constitution()`.
- `321ec0a fix : watermark and clippy` — `COMPLETED_THROUGH_EPIC`→1, `LedgerPortConformance` Epic 1→3, `while_let_on_iterator` fix. Do not re-touch.
- `671bf00 2-1-constitution-as-data-model-shape-parameter-split` — the 5 SHAPE enums + `Constitution` VO + `constitution_version()` + `default_constitution_0()` + golden vectors + `reference_constitution*()`.
- Patterns to reuse: `LedgerWriterPort`/`PgLedgerWriter` hash-chain write path + `DomainEvent`/`CanonicalEncode` extension recipe (5-site exhaustive match); `ports/ledger.rs` typed-error template; `ports/projection.rs` store-with-drop template; `ports/notification.rs` seam-first + outcome-as-event doctrine; `testkit/conformance/ledger.rs` + `adapters/tests/pg_ledger.rs` (testcontainers) conformance; `testkit/panic_adapters.rs` (D29 replay panic); `xtask` two-pole GREEN/RED + `pc_*` + gate `Pending→Implemented`; golden `include_bytes!`/mutant-encoder.

### Out of scope (do NOT do here — push to the named story)

- `PolicySlice` type + `RoundOpened` embedding + event-sourced policy inputs + round-halt-on-poison wiring → **Story 2.4** _[D6, D33.b line 265]_
- Static **admissibility validator** (threshold ∈ (0, electorate], totality-over-domain, unreachable-quorum, rank/title/seniority-as-weight rejection) + honest bootstrap / provisional mode / no-implicit-owner **enforcement** + all parameter-domain validation → **Story 2.5** _[D33.a, D33.f]_
- OS-keyring / cloud-KMS **key custody**, rotation, revocation, write-only secret fields → **Epic 4 Story 4-2** _[D24, D39]_ (2.3 uses a narrow `SigningKeyPort` + deterministic test key only)
- Constitution meta-convergence **governance process** (dwell filter, doom-loop governor, anti-capture telemetry, Constitution Guardian) → **v2** _[D33.c–g; arch line 665]_ (2.3 ships only the event type + admin-gated genesis so meta-convergence is later "just another producer")
- Consent decision-rule fold, vote collection, weighting fold → **Epic 7** ; lazy-consensus process → **Epic 8** _[D33.b consumers]_
- Session-config amendment UI (`ConstitutionAmended` from a settings edit) → **Epic 11 (11-1)** _[epics.md line 1608]_
- Real Sigstore Rekor v2 network client → **DEFERRED to a follow-on / Epic 4** (decision locked 2026-07-07). 2.3 ships the `AnchoringPort` seam + event-sourced anchoring fact + fake/panic adapters + chaos test only.

### Project structure notes

- **Constitution is its own aggregate stream** (arch line 534 "CONFIRMED seam — own clock, D33") — the events flow through the existing per-stream hash-chain with a constitution `stream_id`. The "own clock" = the independent versioning/lineage axis (this story), not a wall-clock. _[Source: architecture.md 534.]_
- **`domain/constitution` (interpreter+events+fold) + `domain/deliberation` (amendment via convergence, later) + `resources/constitution` (seed).** This story stays in `domain/constitution` + the new ports/adapters; it does NOT create `domain/deliberation` (that is where meta-convergence produces amendments in later epics). _[Source: architecture.md 597.]_
- **Ports in `application/ports`, adapters in `adapters` (ssr/`pg`-gated), two-pole tests in `xtask/tests`** — structural constraints (Guard A/B; gate scanner search paths), not preferences. _[Source: architecture.md 571; xtask/src/gates/mod.rs:132.]_
- **`FirstRealPortProvesMetaLoop` is the natural gate for the first real constitution port** — the `ConstitutionStorePort` + producer-agnostic `ConstitutionAmended` prove meta-convergence can later plug in unchanged. _[Source: xtask/src/gates/mod.rs:154; architecture.md v1-cut 289.]_

### References

- _[epics.md#Epic-2 overview lines 575–580]_ — substrate-by-design; constitution-as-data seam; content-addressed amendments; signed/anchored Genesis; FR-45/FR-35 consumers.
- _[epics.md#Story-2.3 lines 621–639]_ — **AC verbatim:** all-change-is-an-event + content-addressed store; three version axes subset-check; F3 lineage + signed/Rekor-anchored genesis + descent hash-chain walk.
- _[epics.md#Story-2.2 lines 601–619]_ / _[2-2 story file]_ — the interpreter/self-check/CAS-contract this story persists; the fold signature 2.3 changes.
- _[epics.md#Story-2.4 lines 641–659]_ / _[#Story-2.5 lines 661–681]_ — where `PolicySlice`/`RoundOpened` and the admissibility validator/honest bootstrap land.
- _[architecture.md D6 line 77]_ — round-open config pin (F4 self-applied).
- _[architecture.md D7 line 79]_ — tamper-evidence: hash-chain + signed checkpoints + external anchoring (v1 required); verify on raw bytes.
- _[architecture.md D13 line 91]_ — schema_version upcasting + reducer_version for multi-year replay.
- _[architecture.md D16 line 97 / F3 line 258]_ — epistemic conservation; non-forgeable lineage.
- _[architecture.md D33 lines 246–253]_ — SHAPE=code / PARAMETER=data; no evaluator.
- _[architecture.md D33.a lines 255–262]_ — substrate fixed point F1–F5 (F3 lineage, F4 temporal firewall, F5 records-never-evaluates).
- _[architecture.md D33.b lines 264–272]_ — **the spine:** replay fingerprint; content-addressed store CAS-miss-panics; keystone self-check; policy-input event-sourcing; decimal-only canonical; **three orthogonal version axes = subset check not cross-product**.
- _[architecture.md D33.f line 285]_ — bootstrap legitimacy; **descent verified by `parent_constitution_hash` chain walked from the trusted, signed, Rekor-anchored `ConstitutionGenesis`**; no implicit owner.
- _[architecture.md v1-cut line 289 / gap-analysis line 665]_ — Genesis/Amended events + admin-gated genesis ship v1; governance process deferred; "just another producer".
- _[architecture.md Pattern-1 395–412, Pattern-2 416–419, Pattern-5 437–440, Pattern-6 445–453]_ — canonical serialization; hash-once; feature-gated adapters + upcaster seam; lexicon.
- _[architecture.md D30 192, D31 218/334, D32 238–242]_ — functional core; port-signature discipline; port conformance (3 adapters + mutation).
- _[architecture.md lines 345–369]_ — test battery: descent-chain (15🔴 line 355), temporal-firewall (15🔴 line 356), genesis-integrity/start-refusal (10🟡 line 365), AnchoringPort chaos (9🟡 line 364).
- _[architecture.md lines 119–131, 509, 571, 597]_ — tech stack (ed25519-dalek 2.2.0, Sigstore Rekor v2, sqlx/Pg18); migration 0004; dependency rule; requirements→structure map.
- _[crates/domain/src/constitution/mod.rs:21–26, 295, 504–567, 574]_ — the charter comment; `INTERPRETER_VERSION`; fold/self-check/resolve to extend; `constitution_version`.
- _[crates/domain/src/lib.rs:104–160, 418–432]_ — `DomainEvent` enum + `CanonicalEncode` + evolve; `canonicalize`; `reference_constitution*` fixtures.
- _[crates/kernel/src/hashchain.rs:33–65]_ — `EventHeader` (schema_version; **do NOT add reducer_version**), `event_hash`, `genesis_prev_hash`.
- _[crates/kernel/src/canonical.rs]_ — `CanonicalEncode`/`Encoder`, `sha256`, `Hash`, `CanonicalBytes`, `MAX_DECIMAL_SCALE=9`.
- _[crates/application/src/ports/{ledger,projection,notification}.rs]_ — port templates (typed errors, store-with-drop, seam-first outcome-as-event).
- _[crates/application/src/projections/mod.rs:5,21]_ — `REDUCER_VERSION` precedent to mirror.
- _[crates/adapters/src/pg/ledger.rs; crates/adapters/tests/pg_ledger.rs]_ — Pg adapter + testcontainers conformance template.
- _[crates/application/src/testkit/{conformance/ledger.rs,panic_adapters.rs}]_ — conformance suite + D29 replay-panic adapters.
- _[xtask/src/gates/mod.rs:69–72, 125, 132, 154–158, 224–297]_ — gate registry; `FirstRealPortProvesMetaLoop`; `MutationEvidence`; `TWO_POLE_TEST_SEARCH_PATHS`; `COMPLETED_THROUGH_EPIC=1`.
- _[xtask/tests/constitution_two_pole.rs; determinism_two_pole.rs]_ — two-pole GREEN/RED pattern to copy.
- _[xtask/src/main.rs]_ — `verify` run-list, `run_meta_guard`, `pc_*` positive-control examples, `regen-golden` (comment_added-only).
- _[crates/domain/tests/{constitution_golden.rs,comment_golden.rs}]_ — bare-VO vs event golden + mutant-encoder patterns.
- _[migrations/0001_events.sql]_ — DDL header/convention template for 0004.
- _[sprint-status.yaml:74, 190]_ — story status (`backlog`→`ready-for-dev`); `atdd_required: 2-3 = P1`.
- _[deferred-work.md]_ — 2.1/2.2 deferrals (parameter-domain validation → 2.5; golden-regen tooling gap; kernel encoder debug-assert-only scale check).
- _[memory: ideapot-rust-atdd-redphase-convention]_ — `atdd_red` feature-gated scaffold; PCs in `xtask verify`.
- _[epic-1-retro-2026-07-03.md]_ — domain-purity/WASM/ATDD-timing/Pg-adapter lessons.

## Dev Agent Record

### Agent Model Used

zai/glm-5.2

### Debug Log References

- `cargo test -p ideapot-domain` — passed.
- `cargo test -p ideapot-application` — passed.
- `cargo test --workspace` — passed: 248 passed, 5 ignored.
- `cargo test -p xtask` — passed.
- `cargo xtask verify` — passed: all guards and positive controls passed.
- `cargo check -p ideapot-web --target wasm32-unknown-unknown --features web` — passed.
- `cargo check -p ideapot-server` — passed.
- `cargo clippy --workspace --all-targets -- -D warnings` — passed.
- `cargo fmt --all -- --check` — passed.
- `cargo sqlx prepare --workspace` — passed with `warning: no queries found`.

### Completion Notes List

- Implemented `ConstitutionGenesis` and `ConstitutionAmended` as canonical domain events with Pg ledger metadata reconstruction, golden vectors, and mutant encoder coverage.
- Added constitution aggregate state, `REDUCER_VERSION`, reducer subset predicate, amendment fold, descent verification, typed break kinds, and temporal firewall checks.
- Added `ConstitutionStorePort`, Pg content-addressed constitution store, migration `0004_constitution.sql`, reusable conformance suite, in-memory/fault tests, and ignored Docker-gated Pg conformance test.
- Added `SigningKeyPort`, deterministic ed25519 adapter, raw-byte genesis verification, and tamper-to-`GenesisSignatureInvalid` coverage.
- Added `AnchoringPort`, `AnchorReceiptRecorded` fact, anchoring service helpers, deterministic/failing/panic anchoring adapters, and replay/chaos tests.
- Flipped `FirstRealPortProvesMetaLoop` to implemented with discoverable two-pole evidence; left Epic 2 watermark and other pending Epic 2 gate rows unchanged.
- Confirmed ATDD red scaffold failed under `atdd_red`, then deleted it after default-on tests carried the contract.
- Verification passed: domain/application/workspace/xtask tests, `cargo xtask verify`, wasm web check, server check, clippy `-D warnings`, rustfmt check, and SQLx prepare (`warning: no queries found`).

### File List

- Cargo.lock
- Cargo.toml
- _bmad-output/implementation-artifacts/sprint-status.yaml
- crates/adapters/Cargo.toml
- crates/adapters/src/anchoring.rs
- crates/adapters/src/lib.rs
- crates/adapters/src/local_file.rs
- crates/adapters/src/pg/constitution_store.rs
- crates/adapters/src/pg/ledger.rs
- crates/adapters/src/pg/mod.rs
- crates/adapters/src/render.rs
- crates/adapters/src/signing_key.rs
- crates/adapters/tests/anchoring.rs
- crates/adapters/tests/pg_constitution_store.rs
- crates/adapters/tests/pg_ledger.rs
- crates/adapters/tests/render.rs
- crates/application/Cargo.toml
- crates/application/src/lib.rs
- crates/application/src/ports/acquisition.rs
- crates/application/src/ports/anchoring.rs
- crates/application/src/ports/constitution_store.rs
- crates/application/src/ports/mod.rs
- crates/application/src/ports/signing_key.rs
- crates/application/src/projections/comment.rs
- crates/application/src/services/anchoring.rs
- crates/application/src/services/comment_handler.rs
- crates/application/src/services/mod.rs
- crates/application/src/testkit/acquisition_stub.rs
- crates/application/src/testkit/conformance/constitution_store.rs
- crates/application/src/testkit/conformance/ledger.rs
- crates/application/src/testkit/conformance/mod.rs
- crates/application/src/testkit/mod.rs
- crates/application/tests/anchoring_port.rs
- crates/application/tests/artifact_atdd_red.rs
- crates/application/tests/atdd_red_projections.rs
- crates/application/tests/comment_handler_integration.rs
- crates/application/tests/constitution_store_port.rs
- crates/application/tests/notification_port.rs
- crates/application/tests/projection_drop_rebuild.rs
- crates/application/tests/render_port.rs
- crates/application/tests/signing_key_port.rs
- crates/domain/src/artifact/mod.rs
- crates/domain/src/comment.rs
- crates/domain/src/constitution/mod.rs
- crates/domain/src/lib.rs
- crates/domain/src/substrate/mod.rs
- crates/domain/tests/anchoring_event.rs
- crates/domain/tests/artifact_atdd_red.rs
- crates/domain/tests/artifact_golden_support.rs
- crates/domain/tests/comment_golden_support.rs
- crates/domain/tests/constitution_event_golden.rs
- crates/domain/tests/constitution_events_red.rs
- crates/domain/tests/constitution_task3_red.rs
- crates/domain/tests/golden/constitution_amended.canonical.hex
- crates/domain/tests/golden/constitution_amended.event_hash.hex
- crates/domain/tests/golden/constitution_amended.input
- crates/domain/tests/golden/constitution_amended.sha256.hex
- crates/domain/tests/golden/constitution_genesis.canonical.hex
- crates/domain/tests/golden/constitution_genesis.event_hash.hex
- crates/domain/tests/golden/constitution_genesis.input
- crates/domain/tests/golden/constitution_genesis.sha256.hex
- crates/kernel/src/canonical.rs
- crates/kernel/src/lib.rs
- crates/server/src/main.rs
- crates/web/src/a11y_shell_keyflow_tests.rs
- crates/web/src/components/comment_composer.rs
- crates/web/src/components/document_view.rs
- crates/web/src/components/shell.rs
- crates/wire/src/lib.rs
- crates/wire/tests/artifact_wire.rs
- crates/wire/tests/comment_wire.rs
- crates/wire/tests/envelope_round_trip.rs
- migrations/0004_constitution.sql
- xtask/src/gates/mod.rs
- xtask/tests/constitution_two_pole.rs
- xtask/tests/projection_two_pole.rs

## Change Log

- 2026-07-07: Story 2.3 drafted (create-story workflow) — Genesis/Amended events + content-addressed store + three version axes + non-forgeable lineage. Scope resolved against 2.1/2.2 out-of-scope tables and the architecture: `reducer_version` is a fold-code constant (NOT an `EventHeader` field, to avoid rebuilding every golden); bookkeeping lives on a new aggregate state (the `Constitution` VO stays pure); two distinct stores (event ledger vs content-addressed constitution store, migration 0004); genesis signing is real ed25519 with custody deferred to 4-2; Rekor anchoring ships as an event-sourced separate-FSM seam; the live Sigstore Rekor v2 network client is **deferred to a follow-on / Epic 4** (user decision 2026-07-07). Flips `FirstRealPortProvesMetaLoop` → Implemented; watermark untouched. Status → ready-for-dev.
- 2026-07-07: **Preflight (Code Review Crew) resolved story-creation issues for long-term correctness.** (a) Fold↔`verify_descent` seam split — `fold_constitution_from_genesis(amendments)` matches `mod.rs:510`; lineage/signature moved to a separate `verify_descent(genesis, amendments)`; the story's earlier `(genesis, amendments)` form mis-cited the doc and was corrected across AC3/Task 3/Flag #5. (b) Signed preimage pinned to `canonicalize(&Constitution)` with re-read→hash→`verify_strict` ordering. (c) Break-kind floor raised 4→5 with explicit `StoredHashMismatch`. (d) `sqlx` 0.9→0.8 to match `Cargo.toml`. (e) Documented `min_reducer_version` running-max policy (enforcement deferred to 2.5), Guard-B-as-a-gate (deferred-work), and `FirstRealPortProvesMetaLoop` structural-vs-behavioral honesty. Verified against baseline `7412814`.
- 2026-07-07: Implemented Story 2.3 — constitution genesis/amended events, content-addressed store, version axes, descent verification, genesis signing, anchoring seam, gate evidence, ATDD cleanup, and full verification sweep.
