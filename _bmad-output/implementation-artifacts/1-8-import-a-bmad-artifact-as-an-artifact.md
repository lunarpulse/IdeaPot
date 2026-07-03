---
baseline_commit: bc6ae3d055344a6328d7f7703e4ab1836c4ebad6
---

# Story 1.8: Import a BMAD artifact as an Artifact

Status: done

## Story

As a Member,
I want to import a BMAD workflow output as an Artifact,
So that I can start a convergence session on an AI-drafted document. *(FR-1, FR-25)*

> **Twelfth implementation story of Epic 1 — the artifact import.** Stories 1.1a–1.7b built the determinism spine, canonical codec, event ledger, projections, wire envelope, notifications, shared renderer, design-token shell, and session-list home. **1.8 now creates the first real domain aggregate beyond the reference `CommentThread`** — an Artifact aggregate that records the import of a BMAD markdown document, retains its source reference, and renders it through the Shared Renderer (1.6) with stable span anchors. This is the bridge from "placeholder content" to "real document." The `AcquisitionPort` with a trivial `LocalFileAdapter` lands here; git/mount adapters are deferred to Epic 4. _[Source: epics.md#Story-1.8 lines 529–547; FR-1; FR-25; architecture.md AcquisitionPort.]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — this is the contract.)_

**AC1 — Import converts to Artifact with stable span anchors**
**Given** the BMAD Adapter and `AcquisitionPort` with a trivial `LocalFileAdapter` (git/mount adapters are deferred to Epic 4)
**When** a supported BMAD output is imported
**Then** it converts to an Artifact without manual reformatting and renders via the Shared Renderer with **stable span anchors**.

_[Source: epics.md#Story-1.8 AC lines 537–539.]_

> **AC1 scope (story-resolved):**
> - "Supported BMAD output" = a markdown file with optional YAML frontmatter (title, status, created, updated fields). The parsing must handle markdown files produced by BMAD workflow skills (PRDs, architecture docs, epics, briefs, etc.) — all are markdown with frontmatter.
> - "Stable span anchors" = each structural block (heading, paragraph, list item, code fence, blockquote, table) receives a deterministic `SpanAnchorId` that is stable across re-import of identical content. The anchor scheme uses a **content-hash-only** approach: `SHA-256(block_type_tag || block_content_utf8)[..12]` truncated to a 12-hex-char string. This produces anchors that are **insertion-stable** (inserting/deleting a neighboring block does NOT change this block's anchor) and **content-aware** (reflecting the block's actual text). **Collision handling:** if two blocks of the same type have identical content, append a disambiguator suffix (e.g. `-1`, `-2`) based on document order — so the first occurrence keeps the bare ID and subsequent duplicates get suffixed. Story 1.9 uses these anchors for comment attachment; the W3C `TextQuoteSelector` fallback in 1.9 handles any remaining re-anchoring needs.
> - "Renders via the Shared Renderer" = the imported markdown body is fed to `ContentRenderPort::render()` (built in Story 1.6) with `ContentProvenance::Human` (BMAD outputs are human-authored artifacts, not AI-derived). The rendered HTML is displayed in the `DocumentView` component.
> - The `LocalFileAdapter` reads a file from a local filesystem path. It is feature-gated behind `#[cfg(feature = "local_fs")]` on the `adapters` crate (Pattern 5 — never in the WASM build).
> - BMAD frontmatter fields (title, status, created, updated) are extracted and stored as Artifact metadata, not discarded.

**AC2 — Source reference retained and import recorded immutably**
**Given** the imported Artifact
**When** it is created
**Then** the **original source reference is retained** (for later Source Grounding + access inheritance) and the import is recorded as an immutable event in the ledger.

_[Source: epics.md#Story-1.8 AC lines 541–543.]_

> **AC2 scope (story-resolved):**
> - "Source reference" = a `SourceRef { kind: SourceKind::LocalFile, uri: String, content_hash: Hash }` value object stored on the `ArtifactImported` event. The `uri` is the original filesystem path. The `content_hash` is the SHA-256 of the raw file bytes. This reference enables later Source Grounding (E6) and access inheritance (E3, via the `SourceCapability` wire envelope field from 1.5a).
> - "Recorded as an immutable event" = an `ArtifactImported` domain event is appended to the artifact's stream via `LedgerWriterPort::append()`, following the same `decide`/`evolve`/hash-chain pattern as `CommentAdded`. The event replays byte-identically (NFR-4).

**AC3 — Re-import creates a new version, never a silent overwrite**
**Given** an updated source
**When** it is re-imported
**Then** a **new Artifact version** is created — never a silent overwrite — and the version event is recorded.

_[Source: epics.md#Story-1.8 AC lines 545–547.]_

> **AC3 scope (story-resolved):**
> - "New Artifact version" = an `ArtifactVersionCreated` domain event is appended to the same artifact stream. The event carries the new source reference (updated `content_hash`), the new span-anchored document, and a `version_number` (monotonically incrementing from 1).
> - "Never a silent overwrite" = `decide()` compares the new `content_hash` against the current state's hash. If identical, it returns `DomainError::NoChange` (a deliberate rejection, not a silent discard). If different, it emits `ArtifactVersionCreated`.
> - The previous version's content is preserved in the event history — the ledger is append-only, so no data is ever lost.
> - Span anchors are recomputed for the new version. Anchor stability across versions is best-effort (content-hash-based anchors survive when the block content is unchanged). Story 1.9's comment anchoring will handle orphaned anchors.

## Tasks / Subtasks

- [X] **Task 1 — Artifact domain aggregate (AC1, AC2, AC3)**
  - [X] Create `crates/domain/src/artifact/mod.rs` with:
    - `ArtifactState` aggregate:
      ```rust
      pub struct ArtifactState {
          pub version: u64,           // per-stream event count
          pub artifact_id: Uuid,
          pub current_version_number: u32,  // business version (1, 2, 3...)
          pub content_hash: Option<Hash>,   // SHA-256 of raw content
          pub title: Option<String>,
          pub source_ref: Option<SourceRef>,
          pub span_anchors: Vec<SpanAnchor>,
      }
      ```
    - `SourceRef` value object: `{ kind: SourceKind, uri: String, content_hash: Hash }`
    - `SourceKind` enum: `LocalFile` (only variant for now; Git, Url deferred to E4)
    - `SpanAnchor` value object: `{ anchor_id: String, block_type: BlockType, content_preview: String, offset: usize }`
    - `BlockType` enum: `Heading { level: u8 }`, `Paragraph`, `ListItem`, `CodeFence`, `Blockquote`, `Table`, `ThematicBreak`
    - Commands: `ImportArtifact`, `ReimportArtifact`
    - Events: `ArtifactImported`, `ArtifactVersionCreated`
    - Pure `decide(state, cmd) -> Result<Vec<DomainEvent>, DomainError>` — rejects empty content, rejects re-import of identical content hash
    - Pure `evolve(&mut state, event)` — updates version, content_hash, span_anchors, source_ref
    - `initial_state()` factory
  - [X] Add `pub mod artifact;` to `crates/domain/src/lib.rs`
  - [X] Extend `DomainEvent` enum with `ArtifactImported(ArtifactImported)` and `ArtifactVersionCreated(ArtifactVersionCreated)` variants
  - [X] Update `crates/domain/src/substrate/mod.rs`: add wildcard arm (or explicit no-ops) in `CommentThreadState::evolve` for the new `DomainEvent` variants — the exhaustive match will break without this
  - [X] Implement `CanonicalEncode` for all new types (follows `CommentAdded` pattern — alphabetical field order, `begin_map`/`field`/`finish_map`)
  - [X] Add golden vectors for BOTH `ArtifactImported` AND `ArtifactVersionCreated` in `crates/domain/tests/golden/` (canonical bytes + SHA-256 digest, matching Story 1.2 pattern)
  - [X] Add new `DomainError` variants: `NoChange` (re-import with identical content), `EmptyContent`
  - [X] Unit tests for `decide`/`evolve` round-trips (happy path, duplicate hash rejection, version increment)

- [X] **Task 2 — Span anchor computation (AC1)**
  - [X] Create a `compute_span_anchors(markdown_source: &str) -> Vec<SpanAnchor>` function in `crates/domain/src/artifact/mod.rs`
  - [X] Parse markdown with `pulldown-cmark` (already a dependency via the `render` feature in adapters — but domain cannot import adapters). **Resolution:** the span-anchor computation is a pure structural parse that lives in `domain` and uses only `pulldown-cmark`'s parser (no rendering). Add `pulldown-cmark` as a dependency of the `domain` crate (parser only, no HTML output — this is a pure function, no I/O, no side effects, Pattern-0 safe).
  - [X] Generate `SpanAnchorId` for each block: `hex(SHA-256(block_type_tag || content_utf8))[..12]` — deterministic, insertion-stable, compact. No `sibling_index` — anchors are content-hash-only so inserting/deleting neighboring blocks cannot invalidate them.
  - [X] Handle duplicate anchors (same type + same content): append `-1`, `-2` etc. suffix by document order. First occurrence keeps the bare 12-hex ID.
  - [X] Tests: same markdown → same anchors; different content → different anchor IDs; anchor list ordered by document position; inserting a block above does NOT change anchors below; duplicate-content blocks get disambiguated suffixes.

- [X] **Task 3 — AcquisitionPort and LocalFileAdapter (AC1, AC2)**
  - [X] Create `crates/application/src/ports/acquisition.rs`:
    ```rust
    #[async_trait]
    pub trait AcquisitionPort: Send + Sync {
        async fn acquire(&self, source: AcquisitionRequest) -> Result<AcquiredContent, AcquisitionError>;
    }

    pub struct AcquisitionRequest {
        pub source_kind: ideapot_domain::artifact::SourceKind, // defined in domain, not duplicated
        pub uri: String,
    }

    pub struct AcquiredContent {
        pub raw_bytes: Vec<u8>,
        pub content_hash: Hash,
        pub metadata: BTreeMap<String, String>, // frontmatter fields
        pub markdown_body: String,              // body after frontmatter
    }

    pub enum AcquisitionError {
        NotFound(String),
        ReadError(String),
        InvalidFormat(String),
    }
    ```
  - [X] Register in `crates/application/src/ports/mod.rs` and re-export from `lib.rs`
  - [X] Create `crates/adapters/src/local_file.rs` implementing `AcquisitionPort`:
    - Read file bytes from the filesystem path
    - Compute SHA-256 content hash via `sha2::Sha256::digest(&raw_bytes)` directly in the adapter (kernel's `sha256()` only accepts `CanonicalBytes`, not raw `&[u8]` — this is intentional; content hashing is not canonical encoding)
    - Parse YAML frontmatter (between `---` delimiters) into metadata map
    - Extract markdown body (everything after the closing `---`)
    - Feature-gate behind `#[cfg(feature = "local_fs")]`
  - [X] Register `local_file` module in `crates/adapters/src/lib.rs`
  - [X] Add testkit stub: `crates/application/src/testkit/acquisition_stub.rs` — in-memory fake that returns pre-set content
  - [X] Unit tests for frontmatter parsing (with/without frontmatter, empty body, Unicode content)

- [X] **Task 4 — Artifact import command handler (AC1, AC2, AC3)**
  - [X] Create `crates/application/src/services/artifact_handler.rs`:
    - `ArtifactCommandInput` struct (parallels `CommandInput`)
    - `handle_import_artifact()` function: acquire → parse anchors → decide → assemble headers → append
    - `handle_reimport_artifact()` function: acquire → compare hash → decide → append version event
    - Follow the retry-on-conflict pattern from `command_handler.rs` (≤3 retries on SSI/VersionConflict)
  - [X] Register in `crates/application/src/services/mod.rs`
  - [X] Integration tests with in-memory fakes (testkit stubs for all ports)

- [X] **Task 5 — Artifact projection (AC1)**
  - [X] Create `crates/application/src/projections/artifact.rs`:
    - `ArtifactSummary` projection: `{ artifact_id, title, current_version, source_uri, last_imported_at, content_hash }`
    - Fold over `ArtifactImported` and `ArtifactVersionCreated` events
    - `ArtifactListSummary` for the session-list home: `{ artifact_id, title, subtitle, last_active }`
  - [X] Register in `crates/application/src/projections/mod.rs`
  - [X] Unit test: fold determinism (same events → same projection)

- [X] **Task 6 — Wire DTOs for artifact events (AC2)**
  - [X] Add to `crates/wire/src/lib.rs`:
    - `ArtifactImportedWire` DTO
    - `ArtifactVersionCreatedWire` DTO
    - `SourceRefWire` DTO
    - `SpanAnchorWire` DTO
  - [X] Golden vector tests for wire round-trip (serde_json serialize → deserialize → equal)

- [X] **Task 7 — Web: Document view renders imported artifact (AC1)**
  - [X] Update `crates/web/src/components/document_view.rs`:
    - Accept rendered HTML content (as a prop or via context/signal)
    - Render the Shared Renderer's sanitized HTML output inside the `<article>` landmark
    - Display artifact metadata (title from frontmatter as `h1`, version info)
    - Each rendered block is wrapped in a container with `data-anchor-id="{anchor_id}"` attribute (for Story 1.9 comment attachment)
    - Preserve the `reading-measure` constraint and editorial typography tokens
  - [X] **Server function** (Dioxus 0.7 `#[server]` macro) to load and render an artifact:
    - `async fn load_artifact(artifact_id: String) -> Result<RenderedArtifact, ServerFnError>`
    - Loads events from `LedgerReaderPort`, folds to current state, renders via `ContentRenderPort`
    - Returns `RenderedArtifact { html: String, title: String, version: u32, anchor_ids: Vec<String> }`
  - [X] Update `Session` route component in `crates/web/src/routes.rs`:
    - The `id` parameter is now used to load the artifact
    - Call the server function to get rendered content
    - Pass rendered content to `DocumentView`

- [X] **Task 8 — Web: Import action on session-list home (AC1)**
  - [X] Add an "Import artifact" action to the session-list home:
    - A command-palette entry (`i` shortcut) for "Import BMAD artifact"
    - For v1, the import is triggered via a file path input (text input in a dialog/modal)
    - **Server function**: `async fn import_artifact(file_path: String) -> Result<ImportResult, ServerFnError>`
    - On success, navigate to `/session/{artifact_id}` to view the imported document
  - [X] Register the import command in `CommandRegistry` at the `Home` route level (register on mount, deregister on unmount — same pattern as Shell's nav commands)
  - [X] **Address the deferred `/session/new` collision** (from Story 1.7b review): either use a distinct route like `/import` for the import flow, or ensure artifact IDs are UUIDs that cannot collide with the string "new"

- [X] **Task 9 — Tests + verification + ATDD scaffold (AC1, AC2, AC3)**
  - [X] **Domain unit tests:**
    - `decide` happy path: ImportArtifact → ArtifactImported event
    - `decide` re-import same hash → DomainError::NoChange
    - `decide` re-import different hash → ArtifactVersionCreated event
    - `evolve` correctly updates state (version, content_hash, span_anchors)
    - `decide`/`evolve` determinism (same inputs → same state)
    - Span anchor stability: same markdown → same anchor IDs
    - Golden vectors: ArtifactImported canonical bytes + hash match golden file
  - [X] **Application integration tests:**
    - Full import flow with testkit fakes: acquire → decide → append → verify events in ledger
    - Re-import flow: import twice with different content → two events, version 2
    - Idempotency: same command_id → first outcome returned
  - [X] **SSR test** (if `DocumentView` changes are significant):
    - Rendered artifact shows title in `h1`
    - Content area has `data-anchor-id` attributes on blocks
    - No raw hex in component code
  - [X] **ATDD red-phase scaffold** (this story is P1 ATDD-required per sprint-status.yaml):
    - Create `crates/domain/tests/artifact_atdd_red.rs` gated by `#![cfg(feature = "atdd_red")]`
    - Add `atdd_red = []` feature to `crates/domain/Cargo.toml` (if not already present)
    - Domain-level scenarios:
      - P1-D01: Import produces a renderable artifact with stable span anchors
      - P1-D02: Source reference is retained on the imported artifact event
      - P1-D03: Re-import creates new version, never overwrites
      - P1-D04: Import of identical content is rejected (no silent duplicate)
    - Application-level scenarios (in `crates/application/tests/artifact_atdd_red.rs`, also `#![cfg(feature = "atdd_red")]`):
      - P1-A01: Full import flow (acquire → decide → append) produces artifact in ledger
      - P1-A02: Re-import with different content creates version 2 in ledger
      - P1-A03: Idempotency — same command_id returns first outcome without new event
    - Positive controls in `xtask verify` (paste-ready template, not compiled tests)
  - [X] **Build verification:**
    - `cargo test --workspace` passes
    - `cargo xtask verify` passes (all existing gates green)
    - `cargo build --features server` and `--features web` and `--target wasm32-unknown-unknown` all succeed
    - Guard A, Guard B, DomainDepPurity, clippy all pass
    - **Guard B critical:** the `web` crate built for `wasm32` must NOT link `adapters` — the `LocalFileAdapter` is server-side only
  - [X] No regressions to existing tests (Shell, SessionListHome, a11y gate, golden vectors)

## Dev Notes

### Disaster-prevention flags (read before coding)

1. **This is the first real domain aggregate beyond the reference `CommentThread`.** Follow the exact `decide`/`evolve` pattern from `crates/domain/src/substrate/mod.rs`. The Artifact aggregate is in a **separate module** (`crates/domain/src/artifact/`) but uses the same `DomainEvent` enum — extend it, don't create a parallel event vocabulary. _[Source: domain/src/substrate/mod.rs; architecture.md D30.]_
2. **Pattern-0 purity is NON-NEGOTIABLE in domain.** No I/O, no `std::time`, no `rand`, no `std::fs`, no `serde_json`, no float. The clippy.toml deny-set enforces this. The `domain` crate has `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, ...)]`. All content reading happens in the adapter (`LocalFileAdapter`), not in domain. _[Source: domain/src/lib.rs:6-11; clippy.toml.]_
3. **`pulldown-cmark` in domain is acceptable for anchor computation.** The parser is a pure function (markdown text → event stream), performs no I/O, and is deterministic. Adding it as a dependency of `domain` does NOT violate Pattern-0. However, the `domain` crate must use only the **parser** (`pulldown_cmark::Parser`), NEVER the HTML renderer (`pulldown_cmark::html::push_html`) — HTML rendering is the `ContentRenderPort`'s job (adapters/render.rs). _[Source: architecture.md D35; Pattern-0.]_
4. **Guard B: `web` on wasm32 links kernel + wire ONLY.** The `AcquisitionPort` trait is in `application` (the `web` crate depends on `application` only under `#[cfg(feature = "server")]`). The `LocalFileAdapter` is in `adapters` (never linked from wasm). Server functions (`#[server]`) compile on the server; the WASM client calls them as HTTP requests. **Do NOT import adapter types in any file that compiles for wasm32.** _[Source: architecture.md AR-4; Story 1.7a Dev Note #5.]_
5. **Server functions are Dioxus 0.7 `#[server]` macros.** They compile to HTTP endpoints on the server and typed RPC calls on the client. The function signature must use types that implement `Serialize + Deserialize` (wire-safe). Inside the server function, you have access to all server-side ports (composition root injects them). _[Source: Dioxus 0.7 docs; crates/server/.]_
6. **Composition root wiring is minimal for v1.** The server crate (`crates/server/`) currently just launches `dioxus::launch(App)`. For this story, port wiring (LedgerWriter, LedgerReader, ContentRender, Acquisition) needs to be available to server functions. Use a `OnceLock<Arc<AppState>>` pattern:
    ```rust
    // crates/server/src/app_state.rs (new file)
    use std::sync::{Arc, OnceLock};
    pub struct AppState {
        pub ledger_writer: Box<dyn LedgerWriterPort>,
        pub ledger_reader: Box<dyn LedgerReaderPort>,
        pub renderer: Box<dyn ContentRenderPort>,
        pub acquisition: Box<dyn AcquisitionPort>,
        pub id_port: Box<dyn IdPort>,
        pub clock_port: Box<dyn ClockPort>,
    }
    static STATE: OnceLock<Arc<AppState>> = OnceLock::new();
    pub fn app_state() -> &'static Arc<AppState> { STATE.get().expect("init before serve") }
    pub fn init_app_state(state: AppState) { STATE.set(Arc::new(state)).ok(); }
    ```
    For v1, inject **testkit fakes** (InMemoryLedgerWriter/Reader, StubRenderPort, AcquisitionStub, FakeId, FakeClock) in `main.rs` before `dioxus::launch(App)`. Real adapters (Pg, SharedRenderer, LocalFileAdapter) are deferred to the first story that needs them wired. Server functions call `app_state()` to access ports. **Do NOT over-engineer** — this minimal wiring is sufficient. _[Source: Story 1.7a deferred items: "real SystemClock/UuidId adapters deferred."]_
7. **Canonical encoding for new events must follow the exact pattern from `CommentAdded`.** Alphabetical field ordering in `encode()`, `begin_map()`/`field()`/`finish_map()`. Add golden vectors in `domain/tests/golden/`. The golden vector gate must catch a field-reordering mutant. _[Source: kernel/canonical.rs; domain/src/lib.rs:83-103; Story 1.2.]_
8. **The `DomainEvent` enum is the single event vocabulary.** Add `ArtifactImported(ArtifactImported)` and `ArtifactVersionCreated(ArtifactVersionCreated)` to the existing `DomainEvent` enum in `domain/src/lib.rs`. The `CanonicalEncode` impl for `DomainEvent` must handle the new variants. Do NOT create a separate `ArtifactEvent` enum. _[Source: domain/src/lib.rs:62-65.]_
9. **The `CommentThread` aggregate/substrate is a REFERENCE implementation, not the production comment system.** Story 1.9 will build the real comment system with W3C anchors. This story's Artifact aggregate is the first REAL aggregate; future stories add more. The command handler pattern (`handle_command` in `services/command_handler.rs`) should be generalized or a new handler created alongside it. _[Source: domain/src/substrate/mod.rs; services/command_handler.rs.]_
10. **Frontmatter parsing is an adapter concern.** The `LocalFileAdapter` parses YAML frontmatter and extracts the markdown body. The domain receives already-parsed content (markdown body + metadata map). Do NOT put YAML parsing in the domain crate (that would require `serde_yaml` which is a serde dependency and Pattern-0 disallows `serde_json` in domain — apply the same principle to `serde_yaml`). _[Source: architecture.md Pattern-0.]_
11. **Commit message pattern:** Use the story key: `1-8-import-a-bmad-artifact-as-an-artifact`. _[Source: Story 1.7a Dev Note #11.]_
12. **Address the deferred `/session/new` collision.** From Story 1.7b review: the placeholder "New session" link navigates to `/session/new`, which could collide with a real session with ID "new". Resolution: artifact IDs are UUIDs (from `IdPort`), so no collision is possible. However, the "New session" button should be updated to trigger the import flow (or stay as a placeholder until further stories). _[Source: deferred-work.md; Story 1.7b review.]_
13. **Empty state on SessionListHome becomes reachable.** Once real artifact data is wired, a fresh instance with zero imports shows the empty state. The existing empty-state copy ("No sessions yet." + "Start one to explore and develop your ideas.") from 1.7b is appropriate. Consider updating the "New session" button to trigger "Import artifact" as its primary action. _[Source: deferred-work.md; Story 1.7b.]_
14. **The `SourceCapability` wire envelope field (from 1.5a) is NOT populated by this story.** The wire envelope already has the `source_capability: Option<SourceCapability>` field reserved. This story records the source reference in the **domain event** (inside the `ArtifactImported` payload). Populating the wire envelope field is deferred to E3/E11 when access inheritance is implemented. The domain event is the source of truth; the wire field is a projection convenience. _[Source: wire/src/lib.rs:124-129; deferred-work.md 1.5a entries.]_
15. **ATDD P1 is required.** The sprint-status.yaml `atdd_required` map marks this story as P1. Follow the ATDD red-phase convention: `#![cfg(feature = "atdd_red")]` gated test file in the domain crate. The scaffolds must fail (RED) before implementation and pass (GREEN) after. _[Source: sprint-status.yaml:187; memory: ideapot-rust-atdd-redphase-convention.]_
16. **`SourceKind` is a domain value object — define it once in `domain::artifact`, never duplicate in the port layer.** The `AcquisitionRequest` in `application/ports/acquisition.rs` references `domain::SourceKind` (via the `application` → `domain` dependency). The adapter's `LocalFileAdapter` receives the port's request type (which carries `SourceKind`), never touches domain directly (Guard A). _[Source: architecture.md Pattern-0; Guard A.]_
17. **Import is server-local-path only (v1).** The `LocalFileAdapter` reads from the server's local filesystem. The web UI's import dialog accepts a server-side file path (not a browser file upload). This is a dev/self-hosting scenario. Browser-based file upload or remote URL acquisition are deferred to Epic 4. _[Source: architecture.md D40; FR-25.]_
18. **Cross-aggregate `evolve` principle (first-time pattern).** This is the first story where two aggregates share the same `DomainEvent` enum. Each aggregate's `evolve` function must ignore events belonging to other aggregates — use a wildcard arm (`_ => {}`) for unrecognized variants. `CommentThreadState::evolve` in `substrate/mod.rs` must add `DomainEvent::ArtifactImported(_) | DomainEvent::ArtifactVersionCreated(_) => {}`, and the new `ArtifactState::evolve` must add `DomainEvent::CommentAdded(_) => {}`. This pattern applies to all future aggregates. _[Source: domain/src/substrate/mod.rs:115-121; first-time cross-aggregate pattern.]_

### Architecture compliance

- **Dependency rule:** `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`, `web = kernel + wire (+ application under ssr)`. New `AcquisitionPort` in `application/ports`. New `LocalFileAdapter` in `adapters` (feature-gated). No violations. _[Source: architecture.md AR-4.]_
- **Guard B:** `web` built for `wasm32` links neither `adapters` nor `application` (except under `ssr`). Server functions compile server-side only. _[Source: architecture.md Pattern 5.]_
- **Pattern-0 (domain purity):** domain module uses only `kernel` + `pulldown-cmark` parser (no I/O, no serde_json). _[Source: clippy.toml; domain/src/lib.rs.]_
- **Pattern-3 (edge-minted IDs):** `artifact_id` (stream ID) and `command_id` are supplied by the caller, never generated inside `decide`. _[Source: ports/determinism.rs.]_
- **Pattern-4 (idempotency):** `(stream_id, command_id)` dedup enforced by `LedgerWriterPort::append`. _[Source: ports/ledger.rs.]_
- **D30 (functional core / imperative shell):** `decide`/`evolve` are pure; the handler orchestrates I/O. _[Source: services/command_handler.rs.]_
- **D35 (shared renderer):** `ContentRenderPort::render()` is the single rendering path. _[Source: ports/render.rs.]_

### Library / framework requirements

- **Dioxus 0.7.x** — pinned. Server functions use `#[server]` macro. _[Source: Cargo.toml.]_
- **pulldown-cmark 0.13** — parser only, in domain crate. The workspace already uses `0.13` in adapters; add to `[workspace.dependencies]` in root `Cargo.toml`: `pulldown-cmark = "0.13"`, then in `crates/domain/Cargo.toml`: `pulldown-cmark = { workspace = true, default-features = false }`. Also update `crates/adapters/Cargo.toml` to use `pulldown-cmark.workspace = true` for version consistency. _[Source: crates/adapters/Cargo.toml already uses 0.13.]_
- **sha2** — already in `kernel` and workspace deps. Kernel's `sha256()` accepts only `CanonicalBytes` (for canonical-encoded event payloads). For raw content hashing (file bytes → content_hash), use `sha2::Sha256::digest()` directly in the adapter. _[Source: kernel/canonical.rs:71.]_
- **serde / serde_yaml** — in adapters ONLY (for frontmatter parsing). The `yaml-rust2` crate is a lighter alternative (no serde dependency); prefer it if adding a new dep. _[Source: Pattern-0 discipline.]_

### File structure requirements

**New files:**
- `crates/domain/src/artifact/mod.rs` — Artifact aggregate (state, commands, events, decide/evolve, span anchor computation)
- `crates/application/src/ports/acquisition.rs` — `AcquisitionPort` trait + request/response types + error type
- `crates/application/src/services/artifact_handler.rs` — import/reimport command handlers
- `crates/application/src/projections/artifact.rs` — `ArtifactSummary` / `ArtifactListSummary` projections
- `crates/application/src/testkit/acquisition_stub.rs` — in-memory fake for `AcquisitionPort`
- `crates/adapters/src/local_file.rs` — `LocalFileAdapter` implementing `AcquisitionPort`
- `crates/domain/tests/golden/artifact_imported.json` — golden vector for `ArtifactImported`
- `crates/domain/tests/golden/artifact_version_created.json` — golden vector for `ArtifactVersionCreated`
- `crates/domain/tests/artifact_atdd_red.rs` — ATDD red-phase scaffold, domain-level (feature-gated)
- `crates/application/tests/artifact_atdd_red.rs` — ATDD red-phase scaffold, application-level (feature-gated)
- `crates/server/src/app_state.rs` — minimal composition root (`OnceLock<Arc<AppState>>`) for server function port access

**Modified files:**
- `crates/domain/src/lib.rs` — add `pub mod artifact;` + extend `DomainEvent` with artifact variants + `CanonicalEncode` impls
- `crates/domain/src/substrate/mod.rs` — add wildcard/no-op arms in `CommentThreadState::evolve` for new `DomainEvent` variants (cross-aggregate pattern)
- `crates/domain/Cargo.toml` — add `pulldown-cmark` dependency (parser only) + `atdd_red` feature
- `crates/application/src/ports/mod.rs` — add `pub mod acquisition;` + re-exports
- `crates/application/src/services/mod.rs` — add `pub mod artifact_handler;`
- `crates/application/src/projections/mod.rs` — add `pub mod artifact;`
- `crates/application/src/testkit/mod.rs` — add `pub mod acquisition_stub;`
- `crates/application/src/lib.rs` — re-export new types (AcquisitionPort, ArtifactImported, etc.)
- `crates/wire/src/lib.rs` — add artifact wire DTOs
- `crates/adapters/src/lib.rs` — add `pub mod local_file;` (feature-gated)
- `crates/adapters/Cargo.toml` — add `local_fs` feature + yaml parsing dep
- `crates/web/src/components/document_view.rs` — render imported artifact HTML with anchor IDs
- `crates/web/src/routes.rs` — update `Session` component to load artifact; add server function
- `crates/web/src/components/session_list_home.rs` — add import action (command palette entry)
- `crates/web/src/a11y_shell_keyflow_tests.rs` — add/update tests for document view with artifact content
- `crates/server/src/main.rs` — add `init_app_state()` call before `dioxus::launch(App)` (inject testkit fakes for v1)
- `crates/server/Cargo.toml` — add `ideapot-application` dependency (for testkit fakes import)
- `Cargo.toml` (root) — add `pulldown-cmark = "0.13"` to `[workspace.dependencies]`

**Unchanged (per scope):**
- `crates/kernel/` — no changes (uses existing canonical/hash-chain primitives)
- `crates/daemon/`, `crates/cli/` — no changes
- `style/tailwind.css` — no new tokens needed
- `migrations/` — no new migrations (artifacts use the existing `events` + `processed_commands` tables; the artifact is just another aggregate stream)

### Testing requirements

**Tier 1 — Unit + integration (ship with this story):**
- Domain `decide`/`evolve` round-trip: import, re-import (different content), reject (same content)
- Span anchor determinism: same markdown → same anchors (multiple runs)
- Span anchor insertion-stability: inserting a block above does NOT change anchors below
- Span anchor collision: two identical-content blocks of same type get disambiguated suffixes
- Golden vectors: `ArtifactImported` AND `ArtifactVersionCreated` canonical bytes match golden files
- `CanonicalEncode` field ordering: mutant test (reorder fields → golden fails)
- Application handler: full import flow with fakes (acquire → decide → append → verify)
- Application handler: re-import flow (two imports → two events, correct versions)
- Application handler: idempotency (same command_id → first outcome)
- Projection fold: import + version → correct summary
- `LocalFileAdapter`: reads file, extracts frontmatter, returns content + hash
- `LocalFileAdapter`: file not found → AcquisitionError::NotFound
- Wire DTO round-trip: serialize → deserialize → equal
- SSR: document view renders artifact title in h1, anchor IDs in DOM
- No raw hex in new component code
- Existing tests pass (no regression)

**Tier 2 — Browser (deferred — needs wasm-bindgen-test infra):**
- Import flow: enter file path → document renders
- Navigation: session-list → imported artifact → back
- Command palette: "Import" entry accessible and functional

**Always-run verifications:**
- `cargo test --workspace`, `cargo xtask verify`
- Guard A, Guard B, DomainDepPurity, clippy all pass
- `--target wasm32-unknown-unknown` web crate compiles clean

### Previous-story intelligence (1-7b)

- **Story 1.7b established the routing model** (`Route::Home` → `SessionListHome`, `Route::Session { id }` → `Shell`). This story keeps the same routing but makes `Session` load real artifact content instead of placeholder workspace.
- **The `DocumentView` currently renders a placeholder** ("Document content placeholder."). This story replaces that with real imported artifact HTML.
- **The session-list home currently uses static `PLACEHOLDER_SESSIONS`**. This story can either add real artifact-backed sessions alongside the placeholders (for gradual migration) or replace them entirely. Recommendation: replace with real data once the server function exists, keeping the empty-state as the real "no artifacts imported yet" path.
- **`ChromeModal` context** (from 1.7b) manages palette/sheet mutual exclusion. The import dialog (if modal) should use this pattern.
- **The `use_hook` pattern** for one-time setup was established in 1.7b. Use it for registering import commands on the Home page.
- **Deferred from 1.7b review:** `register_nav_commands`/`setup_shell_keyboard` unconditional-setup-on-every-render leak (predating 1.7b). Do not fix in this story — it is out of scope and pre-existing.
- **Agent model used in 1.7b:** zai/glm-5.2
- **Deferred from 1.7b review:** Empty state unreachable (now addressable), `/session/new` collision (resolved by UUID artifact IDs), Shell listener leak (pre-existing, out of scope).

### Git intelligence (recent commits)

- `bc6ae3d 1-7b-session-list-home-entry-surface` — most recent commit, established routing + session list.
- `9ca3458 dioxus landed` — framework migration from Leptos.
- `bfd27b7 1-7a-design-tokens-3-view-shell-command-palette-skeleton-a11y-gate` — shell + command palette.
- `fb8e59f 1-6-shared-renderer-server-side-markdown-diagrams-to-sanitized-output` — ContentRenderPort + SharedRenderer adapter.
- The web crate has: `routes.rs`, `app.rs`, `components/{shell, session_list_home, document_view, app_header, command_palette, dag_view, outline_rail, consensus_rail, convergence_panel}.rs`.
- The adapters crate has: `render.rs` (SharedRenderer), `pg/` (Postgres ledger), `llm.rs` (stub), `sandbox.rs` (stub), `local_file.rs` (to be created).

### Out of scope (do NOT do here — push to the named story)

- Comment anchoring to spans → **Story 1.9** _[FR-2]_
- Git/mount/URL acquisition adapters → **Epic 4** _[FR-40, FR-41]_
- Source-inherited access boundaries → **Story 3.4** _[FR-26]_
- Real-time multiplayer / SSE → **Story 3.1** _[FR-3]_
- ContentBuffer block/version seam → **Story 3.3**
- Session CRUD domain model (create/delete/rename sessions) → **deferred (additive)**
- Wire→domain translation layer → **deferred (Story 1.7a+ scope)**
- Real `SystemClock`/`UuidId` adapter wiring → **use testkit fakes for now; real adapters deferred**
- Populating `SourceCapability` wire envelope field → **E3/E11**
- Provenance DAG visualization of import events → **Story 10.1**
- Region maturity on imported content → **Story 8.1a**
- Multi-session management (listing, archiving, deleting) → **deferred**

### Project structure notes

- **Artifact stream uses the existing `events` table.** Each artifact is a separate stream (unique `stream_id`). No new migration needed — the append-only ledger from Story 1.3a handles all aggregate types.
- **The artifact `stream_id` doubles as the "session ID"** on the web layer. When the user navigates to `/session/{id}`, `id` is the artifact's `stream_id` (a UUID). This naturally resolves the `/session/new` collision (UUIDs don't collide with the string "new").
- **Naming convention:** `VerbNoun` for commands (`ImportArtifact`), `NounVerbed` for events (`ArtifactImported`), `NounPort` for ports (`AcquisitionPort`). _[Source: architecture.md Pattern-6.]_

### References

- _[epics.md#Story-1.8 lines 529–547]_ — AC verbatim; import BMAD artifact.
- _[epics.md#Epic-1 overview lines 317–322]_ — Epic objectives; FR-1, FR-25.
- _[architecture.md AR-4]_ — Hexagonal ports & adapters, dependency rule.
- _[architecture.md D30]_ — Functional core / imperative shell.
- _[architecture.md D35]_ — ContentRenderPort, shared renderer.
- _[architecture.md Pattern-0]_ — Domain purity discipline.
- _[architecture.md Pattern-3]_ — Edge-minted IDs/time.
- _[architecture.md Pattern-4]_ — Command idempotency.
- _[EXPERIENCE.md line 309]_ — "Daniel imports a BMAD output as an Artifact."
- _[EXPERIENCE.md line 266]_ — "Inputs & Sources" (re-import creates new version, never silent overwrite).
- _[Story 1.2]_ — Canonical codec + golden vectors (the pattern for canonical encoding).
- _[Story 1.3a]_ — Append-only ledger + decide/evolve + command handler.
- _[Story 1.6]_ — Shared renderer (ContentRenderPort + SharedRenderer adapter).
- _[Story 1.7b]_ — Session-list home, routing, placeholder sessions.
- _[crates/domain/src/substrate/mod.rs]_ — Reference decide/evolve pattern.
- _[crates/application/src/services/command_handler.rs]_ — Command handler pattern.
- _[crates/application/src/ports/render.rs]_ — ContentRenderPort contract.
- _[crates/application/src/ports/ledger.rs]_ — LedgerWriterPort/LedgerReaderPort contracts.
- _[crates/wire/src/lib.rs]_ — Wire envelope + DTO patterns.
- _[crates/adapters/src/render.rs]_ — SharedRenderer adapter implementation.
- _[deferred-work.md]_ — Deferred items from 1.5a, 1.7a, 1.7b affecting this story.
- _[sprint-status.yaml:187]_ — ATDD P1 required for this story.

## Dev Agent Record

### Agent Model Used

kimi-code/kimi-for-coding

### Debug Log References

- Fixed compilation errors in `xtask/src/main.rs` (refutable `CommentAdded` pattern) and `crates/adapters/src/pg/ledger.rs` (missing `ArtifactImported`/`ArtifactVersionCreated` event handling) introduced by extending `DomainEvent`.
- Added `serde` dependency to `crates/web/Cargo.toml` so server-function DTOs (`RenderedArtifact`, `ImportResult`) derive `Serialize`/`Deserialize`.
- Added `ideapot-kernel` to `crates/server/Cargo.toml` to construct `Hash` in `main.rs`.
- Added `ProjectionFold` import in `crates/web/src/routes.rs` for `ArtifactSummary::fold`.
- Web SSR tests required `CommandRegistry` and `ChromeModal` context providers in the empty-state `Root` harness.

### Completion Notes List

- Completed Task 7: web `DocumentView` accepts rendered-artifact props; `load_artifact` server function reads events, folds to `ArtifactSummary`, renders via `ContentRenderPort`, and injects `data-anchor-id` attributes into top-level block tags.
- Completed Task 8: `SessionListHome` registers an `i` command-palette entry for "Import BMAD artifact" and renders an inline file-path dialog; on success it navigates to `/session/{artifact_id}` (UUIDs resolve the prior `/session/new` collision).
- Completed Task 9: added domain-level ATDD red-phase scaffold (`crates/domain/tests/artifact_atdd_red.rs`), application-level ATDD scaffold (`crates/application/tests/artifact_atdd_red.rs`), and an SSR test for `DocumentView` rendering title, version, and anchor ids. Verified with `cargo test --workspace --features atdd_red`, `cargo clippy --workspace --all-targets --features atdd_red`, `cargo check --target wasm32-unknown-unknown --features web`, and `cargo xtask verify` (ALL GUARDS PASSED).
- Fixed refutable pattern in `crates/domain/tests/atdd_red_ledger.rs` after extending `DomainEvent`.

### Change Log

- `crates/web/src/routes.rs`: add `RenderedArtifact`, `ImportResult`, `load_artifact`, `import_artifact`, `inject_anchor_ids`, and update `Session` route to load artifact content.
- `crates/web/src/components/document_view.rs`: accept `html`, `title`, `version`, `anchor_ids` props; render in `<article>` landmark.
- `crates/web/src/components/session_list_home.rs`: add "Import artifact" button and inline dialog, register palette command.
- `crates/web/src/components/shell.rs`: accept `ShellProps` and pass them to `DocumentView`.
- `crates/web/src/app_state.rs`: new server-side `OnceLock<Arc<AppState>>` composition root.
- `crates/web/src/a11y_shell_keyflow_tests.rs`: provide missing contexts for `SessionListHome` harness; update assertions for "Import artifact" button; add SSR test for `DocumentView`.
- `crates/web/src/lib.rs`: export `app_state` module.
- `crates/web/Cargo.toml`: add `serde` dependency.
- `crates/server/src/main.rs`: initialize `AppState` with testkit fakes before `dioxus::launch`.
- `crates/server/Cargo.toml`: add `ideapot-kernel` dependency.
- `crates/adapters/src/pg/ledger.rs`: handle `ArtifactImported`/`ArtifactVersionCreated` in `event_type_name`, `build_metadata`, and `reconstruct_event`; fix redundant closure.
- `xtask/src/main.rs`: fix refutable `CommentAdded` pattern in golden input.
- `crates/domain/tests/artifact_atdd_red.rs`: new ATDD red-phase domain tests.
- `crates/application/tests/artifact_atdd_red.rs`: new ATDD red-phase application tests.
- `crates/domain/tests/atdd_red_ledger.rs`: add wildcard arm after extending `DomainEvent`.

### File List

New files:
- `crates/domain/src/artifact/mod.rs`
- `crates/domain/tests/artifact_atdd_red.rs`
- `crates/domain/tests/artifact_golden.rs`
- `crates/domain/tests/artifact_golden_support.rs`
- `crates/domain/tests/golden/artifact_imported.canonical.hex`
- `crates/domain/tests/golden/artifact_imported.event_hash.hex`
- `crates/domain/tests/golden/artifact_imported.input`
- `crates/domain/tests/golden/artifact_imported.sha256.hex`
- `crates/domain/tests/golden/artifact_version_created.canonical.hex`
- `crates/domain/tests/golden/artifact_version_created.event_hash.hex`
- `crates/domain/tests/golden/artifact_version_created.input`
- `crates/domain/tests/golden/artifact_version_created.sha256.hex`
- `crates/application/src/ports/acquisition.rs`
- `crates/application/src/services/artifact_handler.rs`
- `crates/application/src/projections/artifact.rs`
- `crates/application/src/testkit/acquisition_stub.rs`
- `crates/application/tests/artifact_atdd_red.rs`
- `crates/adapters/src/local_file.rs`
- `crates/web/src/app_state.rs`
- `crates/web/src/components/session_list_home.rs` (rewritten from placeholder)
- `crates/wire/tests/artifact_wire.rs`

Modified files:
- `Cargo.toml`
- `Cargo.lock`
- `_bmad-output/implementation-artifacts/sprint-status.yaml`
- `_bmad-output/implementation-artifacts/1-8-import-a-bmad-artifact-as-an-artifact.md`
- `crates/adapters/Cargo.toml`
- `crates/adapters/src/lib.rs`
- `crates/adapters/src/pg/ledger.rs`
- `crates/application/src/lib.rs`
- `crates/application/src/ports/mod.rs`
- `crates/application/src/projections/mod.rs`
- `crates/application/src/services/mod.rs`
- `crates/application/src/testkit/conformance/ledger.rs`
- `crates/application/src/testkit/mod.rs`
- `crates/domain/Cargo.toml`
- `crates/domain/src/lib.rs`
- `crates/domain/src/substrate/mod.rs`
- `crates/domain/tests/atdd_red_ledger.rs`
- `crates/domain/tests/golden_support.rs`
- `crates/kernel/Cargo.toml`
- `crates/kernel/src/canonical.rs`
- `crates/server/Cargo.toml`
- `crates/server/src/main.rs`
- `crates/web/Cargo.toml`
- `crates/web/src/a11y_shell_keyflow_tests.rs`
- `crates/web/src/components/document_view.rs`
- `crates/web/src/components/shell.rs`
- `crates/web/src/lib.rs`
- `crates/web/src/routes.rs`
- `crates/wire/src/lib.rs`
- `xtask/src/main.rs`

### Review Findings (Group 1: Domain + Kernel — 2026-07-02)

- [x] [Review][Patch] Container-block anchors empty — propagate child content to parent on frame pop with newline delimiter; makes ListItem/Blockquote insertion-stable per spec (team consensus: Option 1) [crates/domain/src/artifact/mod.rs:237-303] ✅ applied
- [x] [Review][Patch] Reject zero-anchor content — add `DomainError::NoRenderableBlocks` guard after `compute_span_anchors`; P1-D01 requires "renderable artifact with stable span anchors" (team consensus: Option 1) [crates/domain/src/artifact/mod.rs:399] ✅ applied
- [x] [Review][Patch] Table blocks unreachable — `Options::ENABLE_TABLES` enabled [crates/domain/src/artifact/mod.rs:238] ✅ applied
- [x] [Review][Patch] Reimport doesn't validate artifact identity — added `cmd.artifact_id != state.artifact_id` guard [crates/domain/src/artifact/mod.rs:454-457] ✅ applied
- [x] [Review][Patch] Hash serde(transparent) serializes as byte array — replaced with custom hex-string Serialize/Deserialize impls [crates/kernel/src/canonical.rs:46-68] ✅ applied
- [x] [Review][Patch] Version overflow unchecked — `checked_add(1).ok_or_else(...)` in decide_reimport [crates/domain/src/artifact/mod.rs:467-469] ✅ applied
- [x] [Review][Patch] make_anchor_id allocates per byte — uses `core::fmt::Write` to pre-allocated string, hashes only first 6 bytes [crates/domain/src/artifact/mod.rs:364-369] ✅ applied
- [x] [Review][Patch] preview_text does two Unicode passes — single-pass via `char_indices().enumerate()` [crates/domain/src/artifact/mod.rs:380-396] ✅ applied
- [x] [Review][Defer] DomainError missing std::error::Error impl — pre-existing, not introduced by this change [crates/domain/src/lib.rs:31-54]
- [x] [Review][Defer] Grapheme cluster boundary in preview_text — chars() can split multi-codepoint graphemes at the 80-char limit; cosmetic, low impact [crates/domain/src/artifact/mod.rs:371-378]
- [x] [Review][Defer] decide split into two functions vs single decide(state, cmd) — spec says follow reference pattern but two typed functions are a reasonable Rust deviation; no behavioral impact [crates/domain/src/artifact/mod.rs:386-448]

### Review Findings (Group 2: Application + Adapters + Wire — 2026-07-02)

- [x] [Review][Patch] Frontmatter delimiter matched by substring not line boundary — changed to `\n---` line-boundary match [crates/adapters/src/local_file.rs:85] ✅ applied
- [x] [Review][Patch] SpanAnchorWire.offset uses usize — changed to u64 [crates/wire/src/lib.rs:214] ✅ applied
- [x] [Review][Defer] Path traversal in LocalFileAdapter — by design for v1 (Dev Note 17: server-local-path only, self-hosting scenario) [crates/adapters/src/local_file.rs:43]
- [x] [Review][Defer] No file-size limit on import — operational concern, not domain logic; defer to deployment configuration [crates/adapters/src/local_file.rs:43]
- [x] [Review][Defer] Retry loop has no backoff — pre-existing pattern (matches command_handler.rs, already in deferred-work.md) [crates/application/src/services/artifact_handler.rs:246]
- [x] [Review][Defer] Wire DTOs have no From/TryFrom domain conversion — deferred per Dev Note 5a/1.5a (wire→domain translation) [crates/wire/src/lib.rs:162-235]
- [x] [Review][Defer] ArtifactSummary returns nil/zero for empty streams — matches existing projection pattern (CommentThreadSummary) [crates/application/src/projections/artifact.rs:36]

### Review Findings (Group 3: Server + Web + Config — 2026-07-02)

- [x] [Review][Patch] inject_anchor_ids corrupts non-ASCII content — rewrote to iterate chars() not bytes() [crates/web/src/routes.rs:158-222] ✅ applied
- [x] [Review][Patch] inject_anchor_ids missing `li` in is_block_tag — added `li` to tag list [crates/web/src/routes.rs:226-232] ✅ applied
- [x] [Review][Patch] Adapters render feature broken — added `features = ["html"]` to pulldown-cmark in adapters Cargo.toml [crates/adapters/Cargo.toml:29] ✅ applied
- [x] [Review][Patch] DocumentView renders empty title with no fallback — added "Untitled" fallback [crates/web/src/components/document_view.rs:17] ✅ applied
- [x] [Review][Patch] init_app_state silently swallows double initialization — added eprintln warning [crates/web/src/app_state.rs:43-46] ✅ applied
- [x] [Review][Defer] Import command registered on every render — pre-existing pattern from 1.7a (already in deferred-work.md) [crates/web/src/components/session_list_home.rs:120]
- [x] [Review][Defer] Placeholder session rows link to non-UUID ids — pre-existing from 1.7b placeholders [crates/web/src/components/session_list_home.rs:156]
- [x] [Review][Defer] Server functions leak internal error details — v1/dev mode pattern; sanitize in production hardening [crates/web/src/routes.rs:104,130,144]
- [x] [Review][Defer] Composition root in web crate vs server crate — structural deviation from spec but functionally correct (#[cfg(feature = "server")] gated) [crates/web/src/app_state.rs]
- [x] [Review][Defer] Global 'i' shortcut may fire while typing — command palette lifecycle from 1.7a [crates/web/src/components/session_list_home.rs:80]
