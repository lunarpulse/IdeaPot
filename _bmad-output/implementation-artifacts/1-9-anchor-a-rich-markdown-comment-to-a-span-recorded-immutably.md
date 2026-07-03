---
baseline_commit: 5b1cf44
---

# Story 1.9: Anchor a rich-markdown comment to a span, recorded immutably

Status: done

## Story

As a Member,
I want to anchor a rich-markdown comment to any span of the Artifact and have it permanently recorded,
So that my feedback is durable, attributed, and traceable — closing the foundation's import→render→comment→recorded loop. *(FR-2, FR-20)*

> **Thirteenth and final implementation story of Epic 1 — the comment anchor.** Stories 1.1a–1.8 built the determinism spine, canonical codec, event ledger, projections, wire envelope, notifications, shared renderer, design-token shell, session-list home, and artifact import. **1.9 replaces the reference `CommentThread` aggregate** (which was a scaffold for golden vectors/codec) with the **real comment system**: W3C-anchored, rich-markdown comments that are rendered via the Shared Renderer and recorded as immutable Provenance DAG events. This closes the Epic 1 walking skeleton: import → render → select span → comment → recorded. _[Source: epics.md#Story-1.9 lines 549–571; FR-2; FR-20; FR-34.]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — this is the contract.)_

**AC1 — Rich-markdown comment anchored to a span with W3C selectors**
**Given** a selected span in the document
**When** I open the composer (`c`) and post a comment
**Then** a **Rich-Markdown Comment** (comment-card, UX-DR3) is anchored with W3C selectors (stable-unit-id + `TextQuoteSelector` + `TextPositionSelector` fallback) and stores its span, author, and timestamp.

_[Source: epics.md#Story-1.9 AC lines 557–559.]_

> **AC1 scope (story-resolved):**
> - "Selected span" = a user text selection within the document body (the rendered `<article>` from Story 1.8's `DocumentView`). The selection identifies one or more blocks via their `data-anchor-id` attributes.
> - "W3C selectors" follow the [W3C Web Annotation Data Model](https://www.w3.org/TR/annotation-model/) selector model:
>   - **`stable-unit-id`**: the `SpanAnchorId` (12-hex content-hash) from Story 1.8's `compute_span_anchors`. This is the primary anchor.
>   - **`TextQuoteSelector`**: `{ exact, prefix, suffix }` — copies the selected text plus ~32 chars of surrounding context. This handles re-anchoring after content edits (e.g., the block text changes but the quote is still findable).
>   - **`TextPositionSelector`**: `{ start, end }` — character offsets within the anchor block. This is the fallback when the quote selector fails (e.g., after large edits).
> - "Rich-Markdown Comment" = the comment body is authored in markdown (matching UX-DR3: Write/Preview composer with markdown toolbar) and rendered via `ContentRenderPort` (the Shared Renderer from Story 1.6) with `ContentProvenance::Human`.
> - The composer opens with the `c` keyboard shortcut (command-palette Definition-of-Done rule from the story-level refinements). The `c` shortcut is registered in the command palette.
> - "Stores its span, author, and timestamp" = these are recorded on the `CommentAnchored` domain event. Author and timestamp are edge-minted via the existing `IdentityPort` (dev-stub) and `ClockPort`.

**AC2 — Comment recorded immutably in the Provenance DAG**
**Given** a posted comment
**When** it is recorded
**Then** it is appended immutably to the Provenance DAG with a causal link to the Artifact span (FR-20), and the comment event **replays byte-identically** (NFR-4).

_[Source: epics.md#Story-1.9 AC lines 561–563.]_

> **AC2 scope (story-resolved):**
> - "Appended immutably" = a `CommentAnchored` domain event is appended to the comment's **own stream** via `LedgerWriterPort::append()`, following the same `decide`/`evolve`/hash-chain pattern as `ArtifactImported`. Comments have their own stream (architecture.md line 537: "comment (own stream — hotspot)") — separate from the artifact document stream.
> - "Causal link to the Artifact span" = the event's `ProvenanceCausation` wire envelope field (from 1.5a) is populated with the `anchor_id` of the target span — this is the first real use of the provenance-causation envelope field. The `artifact_id` on the event is the cross-aggregate reference linking the comment to its artifact.
> - "Replays byte-identically" = the `CanonicalEncode` impl for `CommentAnchored` produces the same bytes from the same inputs. Golden vectors are added to `domain/tests/golden/`.
> - The reference `CommentThread` aggregate from `substrate/mod.rs` remains as the golden-vector reference but is NOT the production comment system.

**AC3 — All Members see all Comment Threads**
**Given** all Members within the source ACL
**When** they view the Artifact
**Then** they see all Comment Threads (transparency-as-defense), and the comment renders via the Shared Renderer (rich markdown, FR-34).

_[Source: epics.md#Story-1.9 AC lines 565–567.]_

> **AC3 scope (story-resolved):**
> - "All Members" = in v1, there is only the dev-stub identity, so all viewers see all comments. Access boundaries (FR-26, source ACL) are deferred to Story 3.4.
> - "Comment Threads" = comments are displayed in the Convergence Panel (right side of the 3-view shell). Each comment is rendered as a `comment-card` (UX-DR3) anchored to its span.
> - "Renders via the Shared Renderer" = the comment body markdown is passed through `ContentRenderPort::render()` with `ContentProvenance::Human` on the server side, and the resulting sanitized HTML is delivered to the client.
> - Thread structure (parent_id / replies) is a seam — this story records `parent_id: Option<CommentId>` on the event but the UI renders a flat list of comments per anchor. Threaded display is deferred.

**AC4 — Stable W3C anchor identity (seam for orphan-tray)**
**Given** a comment whose anchor identity must survive later applied changes
**When** the anchor is stored
**Then** it uses the stable W3C selector identity from Story 1.8 (re-anchor/orphan *transitions* and the orphan-tray UI are deferred to Epic 3, but the anchor identity is stable here — never byte offsets).

_[Source: epics.md#Story-1.9 AC lines 569–571.]_

> **AC4 scope (story-resolved):**
> - The `CommentAnchor` value object carries all three selector types (stable-unit-id, TextQuoteSelector, TextPositionSelector). If a block is deleted or its content changes, the comment is NOT orphaned in this story — the anchor identity is simply recorded as-is. The orphan-tray (UX-DR20) and re-anchoring transitions are deferred to Epic 3 (Story 3.3).
> - The anchor uses the `SpanAnchorId` from Story 1.8 as the primary selector. If the block no longer exists (e.g., after a re-import), the comment becomes visually unattached — but the anchor data is preserved in the event for later re-anchoring.

## Tasks / Subtasks

- [x] **Task 1 — Comment domain model (own-stream aggregate) + W3C Span VO (AC1, AC2, AC4)**
  - [x] Create `crates/domain/src/value.rs` with the shared `Span` W3C selector VO:
    - `Span` (W3C Web Annotation selector composite):
      ```rust
      pub struct Span {
          pub anchor_id: String,          // SpanAnchorId from 1.8 (stable-unit-id)
          pub text_quote: TextQuoteSelector,
          pub text_position: TextPositionSelector,
      }
      pub struct TextQuoteSelector {
          pub exact: String,
          pub prefix: String,   // ~32 chars before selection
          pub suffix: String,   // ~32 chars after selection
      }
      pub struct TextPositionSelector {
          pub start: u32,       // char offset within the anchor block
          pub end: u32,
      }
      ```
    - These are shared VOs in `domain/value/` (architecture.md line 541: "shared VOs: Span(W3C selector) · Weight · BlastRadius · …"). Later epics reuse `Span` for proposal anchoring, blast-radius, etc.
  - [x] Create `crates/domain/src/comment.rs` — the comment aggregate (own stream, separate from artifact):
    - `CommentState` aggregate:
      ```rust
      pub struct CommentState {
          pub version: u64,          // per-stream event count
          pub artifact_id: Uuid,     // cross-aggregate ref (by ID, never import)
          pub comment_ids: BTreeSet<Uuid>,
      }
      ```
    - `initial_state() -> CommentState` factory
    - `AnchorComment` command (Pattern-6 naming: VerbNoun):
      ```rust
      pub struct AnchorComment {
          pub stream_id: Uuid,        // comment stream (NOT artifact stream)
          pub command_id: Uuid,       // idempotency key
          pub comment_id: Uuid,       // edge-minted via IdPort
          pub artifact_id: Uuid,      // cross-aggregate ref to artifact
          pub author_id: String,      // from IdentityPort
          pub body: String,           // markdown source
          pub anchor: Span,           // W3C selector from value.rs
          pub parent_id: Option<Uuid>,  // thread seam
      }
      ```
    - `CommentAnchored` event (Pattern-6 naming: NounVerbed):
      ```rust
      pub struct CommentAnchored {
          pub comment_id: Uuid,
          pub artifact_id: Uuid,
          pub author_id: String,
          pub body: String,
          pub anchor: Span,
          pub parent_id: Option<Uuid>,
      }
      ```
    - `decide(state: &CommentState, cmd: AnchorComment) -> Result<Vec<DomainEvent>, DomainError>`:
      - Reject if `cmd.body.trim().is_empty()` (empty comment body)
      - Reject if `state.comment_ids.contains(&cmd.comment_id)` (duplicate comment)
      - Emit `DomainEvent::CommentAnchored(…)`
      - **NOTE:** Anchor-ID validation against the artifact's span_anchors is NOT done in `decide()` — the comment aggregate does not import the artifact aggregate (cross-boundary references go by ID only, architecture line 569). Anchor validation is the **handler's** responsibility: the handler loads the artifact state first, checks the anchor_id exists in `span_anchors`, then calls `decide()` on the comment aggregate. This keeps `decide()` pure and domain-local.
    - `evolve(state: &mut CommentState, event: &DomainEvent)`:
      - `CommentAnchored(ca)` → insert `ca.comment_id` into `comment_ids`, increment `version`
      - Other variants → ignored (cross-aggregate)
  - [x] Add `pub mod value;` and `pub mod comment;` to `crates/domain/src/lib.rs`
  - [x] Extend `DomainEvent` enum with `CommentAnchored(CommentAnchored)` variant
  - [x] Update `CommentThreadState::evolve` in `substrate/mod.rs`: add `DomainEvent::CommentAnchored(_) => {}` (cross-aggregate ignore)
  - [x] Update `ArtifactState::evolve` in `artifact/mod.rs`: add `DomainEvent::CommentAnchored(_) => {}` (cross-aggregate ignore)
  - [x] Implement `CanonicalEncode` for `Span`, `TextQuoteSelector`, `TextPositionSelector`, `CommentAnchored` (alphabetical field order, `begin_map`/`field`/`finish_map`)
  - [x] Add golden vectors for `CommentAnchored` in `domain/tests/golden/` (canonical bytes + SHA-256 digest)
  - [x] Add new `DomainError` variant: `InvalidAnchor(String)` — the anchor_id does not exist on the artifact (raised by the handler, not by `decide`)
  - [x] Unit tests: `decide` happy path, reject empty body, reject duplicate comment_id, `decide`/`evolve` determinism

- [x] **Task 2 — Comment command handler (AC1, AC2)**
  - [x] Create `crates/application/src/services/comment_handler.rs`:
    - `CommentCommandInput` struct (parallel to `ArtifactCommandInput`):
      ```rust
      pub struct CommentCommandInput {
          pub artifact_stream_id: Uuid,  // for anchor validation
          pub comment_stream_id: Uuid,   // comment's own stream
          pub command_id: Uuid,
          pub comment_id: Uuid,
          pub recorded_at: i64,
          pub event_id_start: u64,
          pub actor: Actor,
      }
      ```
    - `handle_anchor_comment()` flow:
      1. **Load artifact events** from `artifact_stream_id` → fold to `ArtifactState` → validate `anchor_id` exists in `state.span_anchors` → `DomainError::InvalidAnchor` if not found
      2. **Load comment events** from `comment_stream_id` → fold to `CommentState` via `comment::evolve`
      3. Call `comment::decide(comment_state, cmd)` (pure)
      4. Assemble `RecordedDomainEvent` with `EventHeader`
      5. Wrap in `EventWithMeta` with `ProvenanceCausation`:
         - `originator` = `Some(ActorWire { kind, id: actor.id.clone() })`
         - `cause_event_ids` = vec containing the `event_id` of the most recent `ArtifactImported` or `ArtifactVersionCreated` event from the artifact stream (the handler already loaded these events for anchor validation — use the last one's `header.event_id`)
      6. Append to the **comment stream** via `LedgerWriterPort::append(vec![event_with_meta])`
    - **Comment stream_id convention:** the comment stream for an artifact is a deterministic derivative of the artifact_id. Use `Uuid::new_v5(artifact_id, b"comments")` or store the comment_stream_id as a projection. The exact strategy should match Pattern-3 (edge-minted IDs). For v1, the handler can accept both stream IDs as input and let the caller (server function) derive the comment stream_id.
    - Follow the retry-on-conflict pattern from `artifact_handler.rs` (≤3 retries on SSI/VersionConflict)
  - [x] **Introduce `EventWithMeta` wrapper** in `crates/application/src/` (e.g. `lib.rs` or a dedicated `types.rs`):
    - `pub struct EventWithMeta { pub recorded: RecordedDomainEvent, pub provenance: Option<ProvenanceCausation> }`
    - Update `LedgerWriterPort::append()` signature: `Vec<RecordedDomainEvent>` → `Vec<EventWithMeta>`
    - Update `artifact_handler.rs`: wrap events in `EventWithMeta { recorded, provenance: None }`
    - Update Pg adapter `append` impl: read `provenance` field and persist as event metadata
    - Update testkit in-memory fake `append` impl: accept `EventWithMeta`, store/ignore provenance
  - [x] Register in `crates/application/src/services/mod.rs`
  - [x] Integration tests with in-memory fakes (verify: anchor validation loads artifact stream, decide runs on comment stream, event appended to comment stream, provenance populated on stored event)

- [x] **Task 3 — Comment projection (AC3)**
  - [x] Create `crates/application/src/projections/comment.rs`:
    - `CommentSummary` projection: `{ comment_id, author_id, body_html, anchor, parent_id, recorded_at }`
    - `ArtifactComments` projection: `{ artifact_id, comments: Vec<CommentSummary> }`
    - Fold over `CommentAnchored` events (ignore Artifact* events)
    - The `body_html` field stores rendered HTML — the projection fold calls `ContentRenderPort::render()` at fold time to pre-render comment bodies
  - [x] Register in `crates/application/src/projections/mod.rs`
  - [x] Unit test: fold determinism

- [x] **Task 4 — Wire DTOs for comment events (AC2)**
  - [x] Add to `crates/wire/src/lib.rs`:
    - `CommentAnchoredWire` DTO
    - `CommentAnchorWire` DTO
    - `TextQuoteSelectorWire` DTO
    - `TextPositionSelectorWire` DTO
  - [x] Golden vector tests for wire round-trip (serde_json serialize → deserialize → equal)

- [x] **Task 5 — Pg adapter: handle CommentAnchored event (AC2)**
  - [x] Update `crates/adapters/src/pg/ledger.rs`:
    - Add `"CommentAnchored"` to `event_type_name()` match
    - Add `CommentAnchored` handling in `build_metadata()` and `reconstruct_event()`
  - [x] Follow the same pattern as `ArtifactImported`/`ArtifactVersionCreated` handling

- [x] **Task 6 — Web: Comment composer + comment-card UI (AC1, AC3)**
  - [x] Create `crates/web/src/components/comment_composer.rs`:
    - Text selection listener on the `DocumentView` `<article>` element
    - On selection + `c` shortcut (or button): open composer panel in the Convergence Panel
    - The composer has a textarea for markdown input and a "Post" button
    - Write/Preview tabs (UX-DR3): the Preview tab renders the markdown via a server function calling `ContentRenderPort::render()`
    - On post: call a server function to `handle_anchor_comment()`
    - Extract `TextQuoteSelector` from the browser selection: `exact` = selected text, `prefix`/`suffix` = 32 chars before/after
    - Extract `TextPositionSelector`: `start`/`end` = character offsets within the anchor block
    - Identify the `anchor_id` from the closest parent `[data-anchor-id]` element
  - [x] Create `crates/web/src/components/comment_card.rs`:
    - Renders a single comment with: rendered HTML body, author attribution, timestamp, anchor indicator
    - Uses design tokens (not raw hex)
    - The machine-utterance styling (UX-DR3: neutral `◇`, `machine-asserted` badge) is a seam — all comments in 1.9 are human-authored (`ContentProvenance::Human`)
  - [x] Create `crates/web/src/components/comment_thread.rs`:
    - Lists all `CommentSummary` items for the current artifact, grouped by `anchor_id`
    - Clicking a comment in the Convergence Panel scrolls the document to the anchored span and highlights it
    - Renders in the Convergence Panel (replaces the placeholder)
  - [x] Update `crates/web/src/components/convergence_panel.rs`:
    - Replace placeholder with `CommentThread` component
    - Pass artifact comments via props or server function
    - **Empty state (UX-DR9 silence-by-design):** When no comments exist, show: "Select text in the document and press `c` to start a conversation." Use `text-ink-faint` token, centered in the panel.
  - [x] Register `c` shortcut in `CommandRegistry` (command-palette DoD rule):
    - Label: "Comment on selection"
    - Shortcut: `c`
    - Action: opens the composer if there is a text selection; otherwise no-op
    - **Discoverability:** The command palette ALWAYS lists this entry (even without a selection). When no text is selected, show it as disabled/greyed (`text-ink-faint`, non-interactive). This lets users discover the shortcut before making a selection.
  - [x] Server functions:
    - `async fn post_comment(artifact_id: String, body: String, anchor_id: String, text_quote: TextQuoteSelectorPayload, text_position: TextPositionSelectorPayload, parent_id: Option<String>) -> Result<CommentResult, ServerFnError>` — calls `handle_anchor_comment()`
    - `async fn load_comments(artifact_id: String) -> Result<Vec<CommentPayload>, ServerFnError>` — loads events, folds to `ArtifactComments`, returns rendered comment data
    - `async fn preview_comment(body: String) -> Result<String, ServerFnError>` — renders markdown to HTML via `ContentRenderPort`

- [x] **Task 7 — Web: Document view selection + anchor highlight (AC1)**
  - [x] Update `crates/web/src/components/document_view.rs`:
    - Add a selection listener (via `eval` / JS interop) that detects text selection within blocks with `data-anchor-id`
    - When a comment is focused in the Convergence Panel, add a highlight class to the corresponding `[data-anchor-id]` block
    - Add CSS for the comment anchor highlight (a subtle background tint using design tokens)

- [x] **Task 8 — Tests + verification + ATDD scaffold (AC1, AC2, AC3, AC4)**
  - [x] **Domain unit tests:**
    - `decide` happy path: `AnchorComment` → `CommentAnchored` event
    - `decide` reject empty body → `DomainError::InvalidCommand`
    - `decide` reject duplicate `comment_id` → `DomainError::DuplicateCommentId`
    - `decide` at version 0 (first comment on artifact) succeeds — own-stream comments start at version 0 normally
    - `evolve` correctly updates `comment_ids` set
    - `decide`/`evolve` determinism (same inputs → same state)
    - Golden vectors: `CommentAnchored` canonical bytes + hash match golden file
    - Cross-aggregate: `CommentThreadState::evolve` ignores `CommentAnchored`
    - Cross-aggregate: `ArtifactState::evolve` ignores `CommentAnchored` (no-op, does NOT increment version)
  - [x] **Application integration tests:**
    - Full comment flow with testkit fakes: load artifact → anchor comment → verify event in comment stream
    - Handler rejects `AnchorComment` when `anchor_id` is absent from artifact's `span_anchors` → `DomainError::InvalidAnchor`
    - Handler rejects `AnchorComment` when artifact stream is empty (no artifact exists) → appropriate error
    - Idempotency: same `command_id` → first outcome returned
    - Provenance causation populated on the stored `EventWithMeta` (cause_event_ids contains latest artifact event_id, originator set)
  - [x] **Wire DTO round-trip tests:**
    - `CommentAnchoredWire` serialize → deserialize → equal
    - `CommentAnchorWire` with all three selectors round-trips
  - [x] **SSR tests:**
    - Comment composer opens on `c` shortcut (command registration exists)
    - Convergence Panel renders comments (not placeholder)
    - Comment-card renders author and body HTML (no raw hex)
  - [x] **ATDD red-phase scaffold** (this story is P1 ATDD-required per sprint-status.yaml):
    - Create `crates/domain/tests/comment_atdd_red.rs` gated by `#![cfg(feature = "atdd_red")]`
    - Domain-level scenarios:
      - P1-D01: Comment anchored to a valid span with W3C selectors (decide produces event with correct Span fields)
      - P1-D02: Comment event canonical encoding matches golden vector (byte-identical replay)
      - P1-D03: Stable W3C anchor identity preserved through decide/evolve round-trip
    - Application-level scenarios (in `crates/application/tests/comment_atdd_red.rs`, also `#![cfg(feature = "atdd_red")]`):
      - P1-A01: Full anchor-comment flow (handler: load artifact → validate anchor → decide → append to comment stream → verify event in ledger)
      - P1-A02: Idempotency — same command_id returns first outcome
      - P1-A03: Provenance causation links comment to artifact span (cause_event_ids populated, originator set)
      - P1-A04: Comment body rendered via Shared Renderer with provenance = Human (rendering is application-layer, not domain)
    - Positive controls in `xtask verify` (paste-ready template, not compiled tests)
  - [x] **Build verification:**
    - `cargo test --workspace` passes
    - `cargo xtask verify` passes (all existing gates green)
    - `cargo build --features server` and `--features web` and `--target wasm32-unknown-unknown` all succeed
    - Guard A, Guard B, DomainDepPurity, clippy all pass
    - No regressions to existing tests (Shell, SessionListHome, a11y gate, golden vectors, artifact tests)

### Review Findings

_Adversarial code review (Blind Hunter + Edge Case Hunter + Acceptance Auditor), 2026-07-03, against `git diff 5b1cf44` (47 files, +3458/-132). Every finding below was cross-checked against source before being recorded._

**Decision needed:**

- [x] [Review][Decision] ~~ATDD P1 red-phase scaffolds deleted without preserved audit trail~~ — **Resolved (user call, 2026-07-03): accepted.** The permanent test suites (`comment_golden.rs`, `comment_handler_integration.rs`, `comment_wire.rs`) satisfy the substantive P1 scenario-coverage requirement; no code change required.
- [x] [Review][Decision] ~~Comment author identity hardcoded to `"member"` instead of wired through `IdentityPort`~~ — **Resolved (user call, 2026-07-03): patch now, both call sites.** Promoted to a Patch finding below.

**Patch findings:**

- [x] [Review][Patch] `c` shortcut does not globally open the composer — AC1 requires "the composer opens with the `c` keyboard shortcut"; `setup_shell_keyboard` only handles `Escape` and `g`-prefix chords, and `CommandPalette` only dispatches a command on Enter/click while the palette is already open. The `comment-on-selection` command is registered in `CommandRegistry` but nothing binds bare `c` to it outside the palette. [`crates/web/src/components/shell.rs:389-482`, `crates/web/src/components/command_palette.rs:96-146`] — **Applied 2026-07-03**: `setup_shell_keyboard` now takes the `CommandRegistry` and binds bare `c` (no modifiers, outside text inputs) to the `comment-on-selection` command's action.
- [x] [Review][Patch] Wire `IdentityPort` into `AppState` and resolve the actor via `current_principal()` in both `post_comment` and `import_artifact`, replacing the hardcoded `id: "member".to_owned()` — satisfies AC1's "edge-minted via the existing IdentityPort" commitment and fixes the same pre-existing 1.8 anti-pattern in the same pass. [`crates/web/src/app_state.rs`, `crates/web/src/routes.rs:162,232`] — **Applied 2026-07-03**: `AppState.identity: Box<dyn IdentityPort>` wired with `DevStubIdentity::new("member")` in `crates/server/src/main.rs`; both server functions now resolve the actor via `state.identity.current_principal().await`.
- [x] [Review][Patch] `setup_selection_listener`/`update_anchor_highlight` are called directly in `DocumentView`'s render body, not wrapped in `use_hook` — every re-render (e.g. on `props.version`/`props.html` change) registers a new `selectionchange` listener without removing the previous one. `AppLayout`'s `setup_app_keyboard` hit and fixed this exact bug class in Story 1.7b (see its own doc comment); `DocumentView` reintroduces it. [`crates/web/src/components/document_view.rs:46-60`] — **Applied 2026-07-03**: both calls now run inside one `use_hook` closure, registered once per mount.
- [x] [Review][Patch] No click-to-scroll-and-highlight when a comment is clicked in the Convergence Panel — Task 6 marks this done, but `CommentCard` only wires `onmouseenter`/`onmouseleave` hover; there is no `onclick`/scroll-into-view handler. [`crates/web/src/components/comment_card.rs:16-24`] — **Applied 2026-07-03**: `onclick` now persists `focused_anchor` and calls a new `scroll_to_anchor` helper (`scroll_into_view`, web-only with a non-web no-op twin).
- [x] [Review][Patch] Comment composer lacks the required markdown toolbar — UX-DR3/Dev Note 21/the mockup all specify a "Write/Preview composer with markdown toolbar"; only Write/Preview tabs and a plain `<textarea>` exist. [`crates/web/src/components/comment_composer.rs:70-122`] — **Applied 2026-07-03**: Bold/Italic/Link toolbar added with selection-aware markdown insertion (web) and a non-web fallback.
- [x] [Review][Patch] `preview_comment` errors silently swallowed — `preview_comment(...).await.ok()` discards the `Err`, leaving a blank preview with no error feedback. [`crates/web/src/components/comment_composer.rs:19-25`] — **Applied 2026-07-03**: a `preview_error` signal surfaces the failure message in the Preview tab.
- [x] [Review][Patch] `load_comments` errors silently swallowed in `CommentThread` — a `ServerFnError` renders an empty panel with no error indication. [`crates/web/src/components/comment_thread.rs:26-29`] — **Applied 2026-07-03**: an explicit error branch renders the failure message instead of the empty state.
- [x] [Review][Patch] Selection anchor/position resolved via `full_text.find(&exact)` — picks the first occurrence of the selected text in the block, so a selection whose exact text repeats earlier in the same block records the wrong offsets (and AC4 "stable anchor identity" is only as stable as this lookup). [`crates/web/src/components/document_view.rs:154-162`] — **Applied 2026-07-03**: rewrote `capture_selection_info` to compute offsets via a `TreeWalker` over the anchor's text nodes (`offset_within_anchor` + UTF-16→char conversion), independent of text repetition.
- [x] [Review][Patch] Multi-block text selection silently collapses to one anchor — `capture_selection_info` resolves only the closest `[data-anchor-id]` ancestor of the range's common-ancestor-container; a selection spanning two blocks attributes to whichever block contains that ancestor, not necessarily either selected block. [`crates/web/src/components/document_view.rs:142-150`] — **Applied 2026-07-03**: added a `start_anchor != end_anchor` guard that rejects cross-block selections (returns `None`) instead of mis-anchoring.
- [x] [Review][Patch] `post_comment` doesn't validate `text_position.start <= end` before persisting a `Span`. [`crates/web/src/routes.rs:182-218`] — **Applied 2026-07-03**: added a guard returning `ServerFnError` when `start > end`.
- [x] [Review][Patch] `ProvenanceCausation.cause_event_ids` uses the artifact stream's unconditional last event (`artifact_events.last()`), not specifically the last `ArtifactImported`/`ArtifactVersionCreated` as Dev Note 9 specifies — currently benign (no other event type is ever appended to an artifact stream yet) but a forward-compatibility landmine the moment a new artifact-stream event type lands. [`crates/application/src/services/comment_handler.rs:219-224`] — **Applied 2026-07-03**: now filters by event type walking backward from the end of the stream.
- [x] [Review][Patch] Duplicate-comment rejection uses the generic `DomainError::InvalidCommand(String)` rather than a distinctly-typed variant — Task 8 names `DomainError::DuplicateCommentId`, but that variant is `u64`-typed (pre-existing, for the reference aggregate) and can't hold a `Uuid`; callers/tests can currently only distinguish "duplicate" from "empty body" by matching the message string. [`crates/domain/src/comment.rs:129-134`] — **Applied 2026-07-03**: added `DomainError::DuplicateComment(Uuid)`; `decide()`'s duplicate path now returns it.
- [x] [Review][Patch] `.comment-anchor-highlight` CSS class is toggled by JS but has no CSS rule — the visible tint comes only from the generic `bg-surface-inset` utility, not the Dev-Note-21-specified `--color-highlight-wash` design token. [`crates/web/src/components/document_view.rs:204-216`, `style/tailwind.css`] — **Applied 2026-07-03**: added a `.comment-anchor-highlight` rule using `--color-highlight-wash`; `bg-surface-inset` toggling removed.
- [x] [Review][Patch] `CommentPayload` drops `text_quote`/`text_position` — the backend computes and stores the full W3C selector triple, but the client-facing DTO forwards only `anchor_id`, so the UI can never surface or fall back to the quote/position selectors. [`crates/web/src/routes.rs:82-89`] — **Applied 2026-07-03**: `CommentPayload` now carries `text_quote`/`text_position`, populated from the projection's `Span` in `load_comments`.
- [x] [Review][Patch] Dead `anchor_ids: Vec<String>` prop on `ConvergencePanelProps` — declared, never read in the component body. [`crates/web/src/components/convergence_panel.rs:6-11`] — **Applied 2026-07-03**: removed from `ConvergencePanelProps` and both call sites in `shell.rs` (`ShellProps.anchor_ids` still feeds `DocumentView`, which does use it).
- [x] [Review][Patch] Empty-state prompt string duplicated verbatim across `ConvergencePanel` and `CommentThread` — same literal text defined in two components; extract to one owner. [`crates/web/src/components/convergence_panel.rs:18-23`, `crates/web/src/components/comment_thread.rs:37-42`] — **Applied 2026-07-03**: extracted to `comment_thread::COMMENT_EMPTY_STATE_PROMPT`, referenced by both components.
- [x] [Review][Patch] `recorded_at` rendered as a raw unformatted `i64` millisecond timestamp in `CommentCard`. [`crates/web/src/components/comment_card.rs:27`] — **Applied 2026-07-03**: formatted via a dependency-free UTC civil-date formatter (Howard Hinnant's `civil_from_days`).
- [x] [Review][Patch] No SSR test asserts pressing `c` actually opens the composer — `a11y_shell_keyflow_tests.rs` only asserts the palette lists the "Comment on selection" entry (direct consequence of the `c`-shortcut finding above). [`crates/web/src/a11y_shell_keyflow_tests.rs:134-138`] — **Applied 2026-07-03**: added `a11y_shell_keyflow_c_opens_comment_composer`, driving the registered action and asserting `composer_open` becomes `true`.

**Deferred:**

- [x] [Review][Defer] Rapid double-click on Post could theoretically double-submit before the `disabled` attribute re-renders in the DOM — deferred, narrow UI race, standard debounce concern not specific to this story's core contract. [`crates/web/src/components/comment_composer.rs:34-68`]
- [x] [Review][Defer] Provenance causation is persisted to Pg JSONB metadata but never reconstructed by `LedgerReaderPort`/`reconstruct_event` — write-only today. [`crates/adapters/src/pg/ledger.rs`] — deferred, explicitly acknowledged as a "best-effort link" in Dev Note 9; full DAG edges are Epic 10 (Story 10.1) scope.
- [x] [Review][Defer] `ProvenanceCausation` is not covered by the hash-chain (stored as plain JSON metadata, not canonicalized) — deferred, same Epic-10 scope as the read-path gap above.

**Dismissed as noise (4):** AC2 prose "populated with the anchor_id of the target span" vs. the code's `event_id`-based `cause_event_ids` — the wire type (`Vec<u64>`) cannot structurally hold a string anchor_id, and Dev Note 9's explicit code sample (which the implementation correctly follows) resolves the ambiguity; flagged for spec-prose cleanup only, not a code defect · "conditional hook usage in `DocumentView` violates Rules of Hooks" — false positive, all four fallback `use_signal` calls execute unconditionally, hook count is render-constant · `u64` cast on `TextPositionSelector` fields in `CanonicalEncode` — matches the established codebase-wide convention (`SpanAnchor::offset` in `artifact/mod.rs` does the identical cast); `CanonicalEncode`'s field API is `u64`-only by design · comment `stream_id` "derived from `artifact_stream_id` instead of `artifact_id`" — false positive, the two are always the same UUID by Story 1.8's own convention (`import_artifact`: `let artifact_id = stream_id;`).

## Dev Notes

### Disaster-prevention flags (read before coding)

1. **The reference `CommentThread` aggregate in `substrate/mod.rs` is NOT the production comment system — DO NOT extend it.** It is a scaffold for golden vectors and the canonical codec (Story 1.2). Story 1.9 adds the real comment system as a new `comment` module in domain. The reference aggregate stays unchanged (its golden vectors are frozen). Create new types (`AnchorComment`, `CommentAnchored`, `CommentAnchor`) — never modify `AddComment` or `CommentAdded`. _[Source: Story 1.8 Dev Note #9; domain/src/substrate/mod.rs.]_

2. **Comments have their OWN stream (separate from the artifact stream).** The architecture marks comments as `comment (own stream — hotspot)` under `domain/artifact/comment` (architecture.md line 537). This means each comment thread for an artifact has its own `stream_id` (distinct from the artifact's `stream_id`). The `AnchorComment` command targets the **comment stream**, not the artifact stream. The comment stream's state tracks `comment_ids` for duplicate rejection. The comment handler loads ONLY comment events for the comment stream. The `artifact_id` is a cross-aggregate reference (by ID, not by importing the artifact module — architecture line 569: "cross-boundary references go by ID + a shared value/ VO"). _[Source: architecture.md line 537 — `artifact/ # document (root) · comment (own stream — hotspot)`; Pattern 6; D1.]_

3. **Comment IDs are `Uuid` (not `u64`).** The reference `CommentThread` used `u64` comment IDs — the real system uses `Uuid` from `IdPort` (edge-minted, Pattern-3). This is consistent with `artifact_id` being `Uuid`. _[Source: architecture.md Pattern-3; ports/determinism.rs.]_

4. **Pattern-0 purity is NON-NEGOTIABLE in the `comment` domain module.** No I/O, no `std::time`, no `rand`, no `std::fs`, no `serde_json`, no float. The `CommentAnchor`, `TextQuoteSelector`, `TextPositionSelector` types are pure value objects. Text extraction for the selectors happens on the CLIENT side (browser), not in the domain. _[Source: domain/src/lib.rs:6-11; clippy.toml.]_

5. **The `c` shortcut registration follows the command-palette DoD rule.** Every story that adds a primary action registers its shortcut + palette entry (story-level refinements, epics.md line 310). The `c` shortcut opens the comment composer. Register it in `CommandRegistry` in the `Shell` component (session-scoped, not home-scoped). _[Source: epics.md#Story-level refinements; UX-DR27.]_

6. **Browser text selection for W3C selectors is a CLIENT-SIDE concern.** The `TextQuoteSelector.exact` = the browser's `window.getSelection().toString()`. The `prefix`/`suffix` are the 32 characters before/after the selection in the anchor block's text content. The `TextPositionSelector.start`/`end` are character offsets within the block. Use Dioxus `eval()` or JS interop to extract these from the browser selection API. _[Source: W3C Web Annotation Data Model §4.2.4 TextQuoteSelector, §4.2.5 TextPositionSelector.]_

7. **Canonical encoding for `CommentAnchored` follows the exact pattern from `CommentAdded` and `ArtifactImported`.** Alphabetical field ordering in `encode()`, `begin_map()`/`field()`/`finish_map()`. Add golden vectors in `domain/tests/golden/`. _[Source: kernel/canonical.rs; domain/src/lib.rs:102-113; Story 1.2.]_

8. **Cross-aggregate `evolve` pattern (established in 1.8).** `ArtifactState::evolve` must add a **no-op** arm for `DomainEvent::CommentAnchored(_) => {}` (cross-aggregate ignore — do NOT increment version or track comment state; comments live on their own stream). `CommentThreadState::evolve` must similarly add `DomainEvent::CommentAnchored(_) => {}`. _[Source: Story 1.8 Dev Note #18; domain/src/substrate/mod.rs:120-123; architecture.md line 537 own-stream.]_

9. **ProvenanceCausation is the FIRST real population of the envelope field — and requires a transport path.** The `provenance_causation` field on `WireEnvelope` (from 1.5a) has been `None` until now. The comment handler sets `originator = Some(actor.id)` and `cause_event_ids = vec![event_id of the most recent ArtifactImported or ArtifactVersionCreated from the artifact stream]`. **Transport gap:** `RecordedDomainEvent` (domain) cannot carry `ProvenanceCausation` (wire) without violating the dependency rule (`domain → kernel only`). Solution: introduce an `EventWithMeta` wrapper in `application`:
    ```rust
    pub struct EventWithMeta {
        pub recorded: RecordedDomainEvent,
        pub provenance: Option<ProvenanceCausation>,
    }
    ```
    Update `LedgerWriterPort::append()` to accept `Vec<EventWithMeta>` instead of `Vec<RecordedDomainEvent>`. The artifact handler passes `provenance: None` (backward-compatible). The comment handler passes `Some(ProvenanceCausation { cause_event_ids, originator })`. The Pg adapter reads the provenance and stores it as metadata. **Blast radius:** `LedgerWriterPort::append` signature, `artifact_handler.rs` call sites (wrap in `EventWithMeta { recorded, provenance: None }`), Pg adapter `append` impl, testkit in-memory fake `append` impl. This is a best-effort link — the full DAG edges (E10) will extend it. _[Source: wire/src/lib.rs:84-107; deferred-work.md 1.5a entries; preflight review Issue #1.]_

10. **Comment rendering reuses `ContentRenderPort::render()` from Story 1.6.** The comment body is rendered with `ContentProvenance::Human` (all comments in 1.9 are human-authored). The `machine-asserted` badge and Clarification Agent reply styling (UX-DR3) are deferred to Epic 5. _[Source: application/ports/render.rs; Story 1.6; UX-DR3.]_

11. **Anchor validation is the HANDLER'S responsibility, not `decide()`'s.** The comment aggregate does not import the artifact aggregate (cross-aggregate references by ID only — architecture.md line 569). The handler loads the artifact stream, folds to `ArtifactState`, checks `anchor_id` exists in `state.span_anchors`, and returns `DomainError::InvalidAnchor(anchor_id)` if not found — BEFORE calling `comment::decide()`. This keeps `decide()` pure and domain-local. _[Source: architecture.md line 569 — "No aggregates/X imports aggregates/Y"; AC1 + AC4.]_

12. **The Convergence Panel replaces its placeholder.** `convergence_panel.rs` currently shows "Panel placeholder." Replace it with the `CommentThread` component that lists comments grouped by anchor. The layout (right column, ~332px) remains unchanged. _[Source: UX-DR22; web/src/components/convergence_panel.rs.]_

13. **Commit message pattern:** Use the story key: `1-9-anchor-a-rich-markdown-comment-to-a-span-recorded-immutably`. _[Source: Story 1.8 Dev Note #11.]_

14. **Guard B remains critical.** The comment-related domain types are in `domain` (via `application`); they MUST NOT be imported in any file that compiles for `wasm32-unknown-unknown` outside `#[cfg(feature = "server")]`. Server functions handle all domain logic; the WASM client calls them as HTTP requests. _[Source: architecture.md AR-4; Story 1.8 Dev Note #4.]_

15. **ATDD P1 is required.** The sprint-status.yaml `atdd_required` map marks this story as P1. Follow the ATDD red-phase convention: `#![cfg(feature = "atdd_red")]` gated test file in the domain crate. The scaffolds must be meaningful scenarios that fail before implementation. _[Source: sprint-status.yaml:188; memory: ideapot-rust-atdd-redphase-convention.]_

16. **Orphan-tray transitions are OUT OF SCOPE.** Story 1.9 records the anchor identity stably. When a block is deleted or changed by a re-import, the comment's anchor data is preserved in the event — but the UI does NOT show an orphan tray. The orphan-tray UI (UX-DR20) and re-anchoring logic are deferred to Epic 3 (Story 3.3). _[Source: epics.md#Story-1.9 AC4; UX-DR20.]_

17. **Thread structure is a seam.** `parent_id: Option<Uuid>` is recorded on the event but the UI renders a flat list per anchor. Threaded/nested display is deferred. _[Source: FR-2 "Comment Threads" — threading is implied but not AC-gated in 1.9.]_

18. **`recorded_at` is edge-minted via `ClockPort`.** The comment handler receives `recorded_at` as a value in `CommentCommandInput` (same pattern as `ArtifactCommandInput`). The timestamp is NOT called via `SystemTime::now()` inside `decide`. _[Source: architecture.md Pattern-3; Story 1.3b; ports/determinism.rs.]_

19. **`EventWithMeta` changes the `LedgerWriterPort::append()` signature — blast radius across 4 files.** The existing `artifact_handler.rs` calls `writer.append(stream_id, command_id, expected_version, recorded_events)` where `recorded_events: Vec<RecordedDomainEvent>`. After this story, the signature becomes `Vec<EventWithMeta>`. The artifact handler wraps each event as `EventWithMeta { recorded, provenance: None }` — a mechanical change with no behavioral difference. The Pg adapter and testkit fake also need the updated signature. Do the `LedgerWriterPort` + `EventWithMeta` changes **first** (before comment_handler.rs) so the existing artifact tests confirm no regression. _[Source: preflight review Issue #1; application/src/services/artifact_handler.rs:283-284.]_

20. **Convergence Panel empty state (UX-DR9).** When no comments exist for the artifact, the panel shows: "Select text in the document and press `c` to start a conversation." Use `text-ink-faint`, centered. Do NOT show an empty `CommentThread` component — show the prompt instead. The mockup at `comment-editor.html` calls this the "silence-by-design empty state." _[Source: UX-DR9; mockups/comment-editor.html; preflight review Issue #2.]_

21. **UX mockup reference for the comment-card and composer.** A complete HTML mockup exists at `_bmad-output/planning-artifacts/ux-designs/ux-IdeaPot-2026-06-21/mockups/comment-editor.html` — self-contained, 480 lines. It shows: (a) a full comment thread with anchored span context + highlight wash, (b) Write/Preview composer tabs with markdown toolbar, (c) optimistic/pending comment state, (d) silence-by-design empty state, (e) dark register variant. Use this as the visual reference for implementing the comment-card and composer components. **Key design tokens:** highlight wash = `{colors.highlight-wash}` (`#FBEFC9` light / `#2C2C19` dark); comment-card background = `{colors.surface-raised}`; border = `{colors.rule}`; active tab underline = `{colors.trust}` (teal). _[Source: mockups/comment-editor.html; DESIGN.md `components.comment-card`.]_

22. **Optimistic comment rendering (UX-DR29) is a SEAM, not implemented in 1.9.** The mockup shows an optimistic/pending comment state with left-border accent and "sending… reconciling by command_id" indicator. This behavior requires SSE real-time transport (Story 3.1). In 1.9, posting a comment is a synchronous server function call. The UI should refresh the comment list after a successful post, not render optimistically. _[Source: UX-DR29; Story 3.1.]_

### Architecture compliance

- **Dependency rule:** `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`, `web = kernel + wire (+ application under ssr)`. New `comment` module in `domain`. New `comment_handler` in `application/services`. New wire DTOs in `wire`. No violations. _[Source: architecture.md AR-4.]_
- **Guard B:** `web` built for `wasm32` links neither `adapters` nor `application` (except under `ssr`). Server functions compile server-side only. _[Source: architecture.md Pattern 5.]_
- **Pattern-0 (domain purity):** comment module uses only `kernel` types. No I/O, no serde_json, no float. _[Source: clippy.toml; domain/src/lib.rs.]_
- **Pattern-3 (edge-minted IDs):** `comment_id`, `command_id`, `recorded_at` are supplied by the caller via ports, never generated inside `decide`. _[Source: ports/determinism.rs.]_
- **Pattern-4 (idempotency):** `(stream_id, command_id)` dedup enforced by `LedgerWriterPort::append`. _[Source: ports/ledger.rs.]_
- **Pattern-6 (naming):** `AnchorComment` (VerbNoun command), `CommentAnchored` (NounVerbed event). _[Source: architecture.md Pattern-6.]_
- **D30 (functional core / imperative shell):** `decide`/`evolve` are pure; the handler orchestrates I/O. _[Source: services/command_handler.rs.]_
- **D35 (shared renderer):** `ContentRenderPort::render()` is the single rendering path for comments. _[Source: ports/render.rs.]_
- **FR-20 (immutable Provenance DAG):** Comment events are append-only ledger entries with hash-chain integrity. _[Source: kernel/hashchain.rs.]_

### Library / framework requirements

- **Dioxus 0.7.x** — pinned. Server functions use `#[server]` macro. _[Source: Cargo.toml.]_
- **No new dependencies in domain.** The `CommentAnchor` / `TextQuoteSelector` / `TextPositionSelector` types are plain structs using only `kernel` types (`Uuid`, `String`, `u32`). _[Source: Pattern-0.]_
- **W3C Web Annotation selectors** — implemented as plain Rust structs, NOT via an external crate. The spec is stable (2017 W3C Recommendation); the IdeaPot model uses a subset (TextQuoteSelector + TextPositionSelector). _[Source: https://www.w3.org/TR/annotation-model/.]_

### File structure requirements

**New files:**
- `crates/domain/src/value.rs` — Shared value objects: `Span` (W3C selector composite), `TextQuoteSelector`, `TextPositionSelector`
- `crates/domain/src/comment.rs` — Comment aggregate (own stream): `CommentState`, `AnchorComment` command, `CommentAnchored` event, `decide`/`evolve`
- `crates/application/src/services/comment_handler.rs` — comment command handler
- `crates/application/src/projections/comment.rs` — `CommentSummary` / `ArtifactComments` projections
- `crates/domain/tests/golden/comment_anchored.canonical.hex` — golden vector
- `crates/domain/tests/golden/comment_anchored.event_hash.hex` — golden vector
- `crates/domain/tests/golden/comment_anchored.input` — golden vector input
- `crates/domain/tests/golden/comment_anchored.sha256.hex` — golden vector
- `crates/domain/tests/comment_golden.rs` — golden vector test
- `crates/domain/tests/comment_atdd_red.rs` — ATDD red-phase scaffold (feature-gated)
- `crates/application/tests/comment_atdd_red.rs` — ATDD red-phase scaffold (feature-gated)
- `crates/web/src/components/comment_composer.rs` — composer UI (Write/Preview, markdown textarea)
- `crates/web/src/components/comment_card.rs` — single comment display
- `crates/web/src/components/comment_thread.rs` — per-anchor comment grouping

**Modified files:**
- `crates/domain/src/lib.rs` — add `pub mod value;` + `pub mod comment;` + extend `DomainEvent` with `CommentAnchored` + `CanonicalEncode` impls + reference golden fixture
- `crates/domain/src/artifact/mod.rs` — add `DomainEvent::CommentAnchored(_) => {}` in `evolve` (cross-aggregate ignore)
- `crates/domain/src/substrate/mod.rs` — add `DomainEvent::CommentAnchored(_) => {}` in `evolve`
- `crates/application/src/services/artifact_handler.rs` — wrap events in `EventWithMeta { recorded, provenance: None }` for backward-compatible `append()` calls
- `crates/application/src/services/mod.rs` — add `pub mod comment_handler;`
- `crates/application/src/projections/mod.rs` — add `pub mod comment;`
- `crates/application/src/ports/ledger.rs` — update `LedgerWriterPort::append()` signature: `Vec<RecordedDomainEvent>` → `Vec<EventWithMeta>`
- `crates/application/src/lib.rs` — re-export new types including `EventWithMeta`
- `crates/application/src/testkit/` — update in-memory fake `append` impl to accept `Vec<EventWithMeta>`
- `crates/wire/src/lib.rs` — add comment wire DTOs
- `crates/adapters/src/pg/ledger.rs` — add `CommentAnchored` to `event_type_name`, `build_metadata`, `reconstruct_event`
- `crates/web/src/components/convergence_panel.rs` — replace placeholder with `CommentThread`
- `crates/web/src/components/document_view.rs` — add selection listener, anchor highlight
- `crates/web/src/components/shell.rs` — register `c` shortcut
- `crates/web/src/components/mod.rs` — add `pub mod comment_composer; pub mod comment_card; pub mod comment_thread;`
- `crates/web/src/routes.rs` — add `post_comment`, `load_comments`, `preview_comment` server functions
- `crates/web/src/a11y_shell_keyflow_tests.rs` — add/update tests for comment composer accessibility
- `xtask/src/main.rs` — update golden input handling for `CommentAnchored` event type

**Unchanged (per scope):**
- `crates/kernel/` — no changes (uses existing canonical/hash-chain primitives)
- `crates/daemon/`, `crates/cli/` — no changes
- `migrations/` — no new migrations (comments use the existing `events` table, same as artifacts)
- `crates/domain/src/substrate/mod.rs` — only a wildcard arm added (no structural change)

### Testing requirements

**Tier 1 — Unit + integration (ship with this story):**
- Domain `decide` round-trip: anchor comment → `CommentAnchored` event → evolve state
- Domain `decide` rejection: empty body, invalid anchor_id, no-artifact state
- `CommentAnchor` W3C selector fields preserved through decide/evolve
- Golden vectors: `CommentAnchored` canonical bytes match golden file
- `CanonicalEncode` field ordering: mutant test (reorder fields → golden fails)
- Cross-aggregate: `CommentThreadState::evolve` ignores `CommentAnchored`; `ArtifactState::evolve` handles it
- Application handler: full comment flow with fakes (load artifact → validate anchor → anchor comment → verify event in comment stream)
- Application handler: reject anchor_id absent from artifact's `span_anchors` → `DomainError::InvalidAnchor`
- Application handler: reject when artifact stream is empty (no artifact exists)
- Application handler: idempotency (same command_id → first outcome)
- Application handler: provenance causation populated on `EventWithMeta` (cause_event_ids + originator)
- `EventWithMeta` backward compatibility: existing artifact handler tests pass unchanged after signature migration
- Projection fold: import + comment → correct summary
- Wire DTO round-trip: `CommentAnchoredWire` serialize → deserialize → equal
- SSR: Convergence Panel renders comments (not placeholder)
- SSR: comment-card renders author and body HTML
- No raw hex in new component code
- Existing tests pass (no regression — all Story 1.8 tests, golden vectors, guard gates)

**Tier 2 — Browser (deferred — needs wasm-bindgen-test infra):**
- Text selection → `c` → composer opens with correct anchor_id
- Post comment → comment appears in Convergence Panel
- Click comment → document scrolls to and highlights anchor block
- Write/Preview tabs toggle in composer

**Always-run verifications:**
- `cargo test --workspace`, `cargo xtask verify`
- Guard A, Guard B, DomainDepPurity, clippy all pass
- `--target wasm32-unknown-unknown` web crate compiles clean

### Previous-story intelligence (1-8)

- **Story 1.8 established the Artifact aggregate with `SpanAnchor`s.** Each block has a `data-anchor-id` attribute in the rendered HTML. Story 1.9 uses these anchors for comment attachment. The `SpanAnchorId` is a 12-hex content-hash string.
- **Story 1.8 introduced the `app_state()` / `OnceLock<Arc<AppState>>` pattern** for server function port access. Reuse this for the comment server functions.
- **Story 1.8's Pg adapter** already handles `ArtifactImported`/`ArtifactVersionCreated` event types in `event_type_name`, `build_metadata`, and `reconstruct_event`. Follow the same extension pattern for `CommentAnchored`.
- **Cross-aggregate `evolve` pattern** was established in 1.8: each aggregate ignores other aggregates' events via wildcard arms. Extend both `ArtifactState::evolve` and `CommentThreadState::evolve` accordingly.
- **Story 1.8 review findings applied:** container-block anchors now propagate child content; zero-anchor content is rejected; table blocks are reachable; reimport validates artifact identity; Hash serializes as hex-string (not byte array); version overflow is checked; inject_anchor_ids handles non-ASCII correctly and includes `li` tags.
- **Agent model used in 1.8:** kimi-code/kimi-for-coding
- **Key deferred items from 1.8 review:** No backoff on retry loop (pre-existing), wire DTOs have no `From`/`TryFrom` domain conversion (deferred), composition root in web crate vs server crate (structural deviation, functionally correct).

### Git intelligence (recent commits)

- `5b1cf44 1-8-import-a-bmad-artifact-as-an-artifact` — most recent commit; established artifact aggregate, span anchors, import flow, server functions for load/import.
- `bc6ae3d 1-7b-session-list-home-entry-surface` — routing + session list.
- `9ca3458 dioxus landed` — framework migration from Leptos.
- `bfd27b7 1-7a-design-tokens-3-view-shell-command-palette-skeleton-a11y-gate` — shell + command palette + design tokens.
- `fb8e59f 1-6-shared-renderer-server-side-markdown-diagrams-to-sanitized-output` — ContentRenderPort + SharedRenderer adapter.

### Out of scope (do NOT do here — push to the named story)

- Comment orphan-tray (UX-DR20) and re-anchoring transitions → **Story 3.3** _[FR-46]_
- Optimistic-concurrency conflict resolution on comments → **Story 3.3** _[FR-46]_
- Real-time comment propagation (SSE) → **Story 3.1** _[FR-3]_
- Source-inherited access boundaries on comments → **Story 3.4** _[FR-26]_
- Clarification Agent reply styling (neutral `◇`, machine-asserted badge) → **Epic 5** _[FR-5; UX-DR3]_
- Comment-as-prompt generation (`@ai`/`/draft`) → **Story 5.7** _[FR-43]_
- Threaded/nested comment display → **additive enhancement**
- CRDT-based concurrent editing in comments → **v2** _[architecture.md AR-12]_
- Real OIDC identity (all comments use dev-stub identity) → **Story 4.1**
- Region maturity awareness in comments → **Story 8.1a** _[FR-44]_
- Notifications on comment post → **Story 3.5** _[FR-33]_
- Provenance DAG visualization of comment events → **Story 10.1** _[FR-21]_

### Project structure notes

- **Comments have their own stream (architecture "hotspot" designation).** Each artifact has an associated comment stream with a separate `stream_id`. The comment handler loads the **artifact stream** for anchor validation (checking `anchor_id` exists in `span_anchors`), then loads the **comment stream** for comment state (`comment_ids` for duplicate rejection). Events are appended to the comment stream, not the artifact stream. This separation avoids contention on the artifact stream when multiple members comment concurrently.
- **The `value.rs` module houses shared VOs.** The `Span` (W3C selector composite) is a shared value object that later epics reuse for proposal anchoring, blast-radius scoping, etc. (architecture.md line 541). It lives in `domain/value/`, not in `comment.rs`.
- **The `comment.rs` module is the comment aggregate.** It has its own `CommentState`, `decide`, `evolve`, and does NOT import the artifact module (cross-aggregate references by ID only). The `comment_handler.rs` in application coordinates the cross-aggregate validation.
- **The Convergence Panel is the comment surface.** Comments are displayed in the right panel (~332px), grouped by `anchor_id`. The document body shows highlight indicators on blocks that have comments.
- **Comment stream_id derivation:** for v1, the comment stream_id can be deterministically derived from the `artifact_id` (e.g., `Uuid::new_v5(artifact_id, b"comments")`). This makes the mapping stable without requiring a separate lookup projection. The exact derivation should be documented in the handler.

### References

- _[epics.md#Story-1.9 lines 549–571]_ — AC verbatim; anchor rich-markdown comment.
- _[epics.md#Epic-1 overview lines 317–322]_ — Epic objectives; FR-2, FR-20.
- _[epics.md#Story-level refinements lines 303–313]_ — Command-palette DoD (`c`→1.9), epistemic-badge render contract, component-extension rule.
- _[architecture.md AR-4]_ — Hexagonal ports & adapters, dependency rule.
- _[architecture.md D1]_ — Append-only fact ledger.
- _[architecture.md D30]_ — Functional core / imperative shell.
- _[architecture.md D35]_ — ContentRenderPort, shared renderer.
- _[architecture.md Pattern-0]_ — Domain purity discipline.
- _[architecture.md Pattern-3]_ — Edge-minted IDs/time.
- _[architecture.md Pattern-4]_ — Command idempotency.
- _[architecture.md Pattern-6]_ — Naming: VerbNoun commands, NounVerbed events.
- _[W3C Web Annotation Data Model §4.2]_ — TextQuoteSelector, TextPositionSelector specification.
- _[UX-DR3]_ — comment-card: first-class rich-markdown object, Write/Preview composer.
- _[UX-DR20]_ — orphan tray (deferred to E3; seam only here).
- _[UX-DR22]_ — 3-view workspace shell layout (Convergence Panel = right column).
- _[UX-DR27]_ — Command palette `c` shortcut for commenting.
- _[Story 1.2]_ — Canonical codec + golden vectors (pattern for canonical encoding).
- _[Story 1.3a]_ — Append-only ledger + decide/evolve + command handler.
- _[Story 1.6]_ — Shared renderer (ContentRenderPort + SharedRenderer adapter).
- _[Story 1.8]_ — Artifact import, SpanAnchors, `data-anchor-id`, server functions, app_state composition.
- _[crates/domain/src/substrate/mod.rs]_ — Reference decide/evolve pattern (NOT the production comment system).
- _[crates/domain/src/artifact/mod.rs]_ — ArtifactState, SpanAnchor, decide/evolve, compute_span_anchors.
- _[crates/application/src/services/artifact_handler.rs]_ — Command handler pattern.
- _[crates/application/src/ports/render.rs]_ — ContentRenderPort contract.
- _[crates/application/src/ports/ledger.rs]_ — LedgerWriterPort/LedgerReaderPort contracts.
- _[crates/wire/src/lib.rs]_ — Wire envelope + DTO patterns, ProvenanceCausation fields.
- _[crates/web/src/components/document_view.rs]_ — Current document rendering with `data-anchor-id`.
- _[crates/web/src/components/convergence_panel.rs]_ — Current placeholder to be replaced.
- _[crates/adapters/src/pg/ledger.rs]_ — Pg adapter event handling pattern.
- _[deferred-work.md]_ — Deferred items from all previous stories.
- _[sprint-status.yaml:188]_ — ATDD P1 required for this story.
- _[architecture.md line 537]_ — `artifact/ # document (root) · comment (own stream — hotspot)` — comments have their own stream.
- _[architecture.md line 541]_ — `value/ # shared VOs: Span(W3C selector) · Weight · BlastRadius · …` — Span is a shared value object.
- _[architecture.md line 569]_ — Cross-aggregate references go by ID + shared value/ VO — no importing between aggregates.
- _[architecture.md D4 line 73]_ — Comments are append-only annotations with W3C selectors; rebase failure → orphan tray.
- _[architecture.md Pattern 8 line 469]_ — Optimistic-vs-authoritative: comments optimistic, body never optimistic.
- _[mockups/comment-editor.html]_ — Complete comment-card + composer mockup (light + dark, Write/Preview, optimistic state, silence-by-design).

## Dev Agent Record

### Agent Model Used

zai/glm-5.2 (primary implementer) + task subagent `WebUI19` (Dioxus frontend, Tasks 6+7)

### Debug Log References

- ATDD red-phase scaffolds (domain/application/wire `comment_atdd_red.rs`) were generated by a prior `testarch-atdd` run; they were written against *speculative* type shapes that drifted from the real `EventHeader`/`ArtifactCommandInput`/`AcquiredContent` APIs. Rather than adapt them, the implementation wrote fresh permanent suites (`crates/domain/tests/comment_golden*.rs`, `crates/application/tests/comment_handler_integration.rs`, always-on `crates/wire/tests/comment_wire.rs`) and deleted the three scaffolds + the transient ATDD checklist. The domain/application `atdd_red` Cargo features remain (used by other stories' scaffolds); the wire `atdd_red` feature was removed since its only consumer was this story's now-permanent test.
- Golden vectors for `CommentAnchored` were generated from `reference_comment_anchored()` fixtures via a throwaway generator test, then frozen into the 4 `.hex`/`.input` files; the `comment_golden.rs` suite asserts byte-identical replay + rejects a reverse-field-order mutant encoder.

### Completion Notes List

- **Task 1 (domain model):** Added shared `value` module (`Span` W3C selector composite + `TextQuoteSelector`/`TextPositionSelector`) and the `comment` aggregate (`CommentState`, `AnchorComment`, `CommentAnchored`, pure `decide`/`evolve`). `DomainEvent::CommentAnchored` variant + `CanonicalEncode` impls (alphabetical field order) + `DomainError::InvalidAnchor`. Cross-aggregate `evolve` no-ops added to both `ArtifactState` and the reference `CommentThreadState`. Golden vectors in `domain/tests/golden/comment_anchored.*` with a mutant-encoder rejection test. 8 inline `decide`/`evolve` unit tests pass.
- **Task 2 (command handler):** Introduced `EventWithMeta { recorded, provenance: Option<ProvenanceCausation> }` in `application` (domain can't carry wire types — AR-4). Migrated `LedgerWriterPort::append` to `Vec<EventWithMeta>`; updated all 4 blast-radius sites (artifact_handler, command_handler, Pg adapter, in-memory fake) plus conformance suite, xtask, and pg_ledger tests — artifact handler passes `provenance: None` (backward-compatible). `comment_handler::handle_anchor_comment` loads the artifact stream first (cross-aggregate anchor validation → `InvalidAnchor`/`ArtifactNotFound`), then the comment stream, calls pure `decide`, wraps the event with `ProvenanceCausation { cause_event_ids: [latest artifact event_id], originator: Some(actor) }`, and appends to the comment stream with ≤3 retry-on-conflict. The in-memory fake gained a test-only `load_events_with_meta` for provenance inspection. 8 application integration tests pass (full flow, invalid anchor, no-artifact, idempotency, provenance causation, backward-compat, projection fold, parent_id seam).
- **Task 3 (projection):** `CommentProjection` folds `CommentAnchored` events into `ArtifactComments`/`CommentSummary`, rendering each body via `ContentRenderPort` with `ContentProvenance::Human` at fold time (`fold_with_renderer`). Cross-aggregate events are ignored. 2 inline fold-determinism tests pass.
- **Task 4 (wire DTOs):** Added `CommentAnchoredWire`, `CommentAnchorWire`, `TextQuoteSelectorWire`, `TextPositionSelectorWire` (Uuid-typed IDs per existing convention; `parent_id` uses `skip_serializing_if`). 5 always-on round-trip tests pass (the speculative `atdd_red`-gated scaffold was lifted to permanent + the wire feature gate removed).
- **Task 5 (Pg adapter):** `CommentAnchored` wired through `event_type_name`, `build_metadata` (now accepts optional `ProvenanceCausation`, embedded under a `"provenance"` metadata key when non-empty), and `reconstruct_event`. No new migrations (provenance rides in the existing `metadata` JSONB column).
- **Tasks 6+7 (web UI):** Comment composer (Write/Preview tabs, Post → `post_comment`), comment-card, comment-thread (grouped by anchor, `load_comments` resource), Convergence Panel replaces its placeholder (silence-by-design empty state with `text-ink-faint`), `c` command registered in the palette (always discoverable, disabled when no selection via a new `Command.disabled` field), document-view selection listener (web-sys Selection/Range → `SelectionInfo` + closest `[data-anchor-id]`) with anchor highlight, and 3 server functions (`post_comment`/`load_comments`/`preview_comment`) deriving `comment_stream_id = Uuid::new_v5(artifact_id, b"comments")`. Delegated to a task subagent (38m); both `--features server` and `--target wasm32-unknown-unknown --features web` builds pass, 9 SSR tests pass.

### File List

**New files:**
- `crates/domain/src/value.rs` — shared W3C selector VOs (`Span`, `TextQuoteSelector`, `TextPositionSelector`)
- `crates/domain/src/comment.rs` — comment aggregate (own stream): `CommentState`, `AnchorComment`, `CommentAnchored`, `decide`/`evolve`, `CanonicalEncode`
- `crates/domain/tests/comment_golden.rs` + `crates/domain/tests/comment_golden_support.rs` — golden vector + mutant-encoder tests
- `crates/domain/tests/golden/comment_anchored.{canonical,sha256,event_hash}.hex` + `comment_anchored.input` — frozen golden vectors
- `crates/application/src/services/comment_handler.rs` — cross-aggregate comment command handler
- `crates/application/src/projections/comment.rs` — `CommentProjection`/`CommentSummary`/`ArtifactComments`
- `crates/application/tests/comment_handler_integration.rs` — 8 application-layer integration tests
- `crates/web/src/components/comment_composer.rs` — Write/Preview composer
- `crates/web/src/components/comment_card.rs` — single comment display
- `crates/web/src/components/comment_thread.rs` — per-anchor comment grouping

**Modified files:**
- `crates/domain/src/lib.rs` — `pub mod value/comment`, `DomainEvent::CommentAnchored`, `DomainError::InvalidAnchor`, `CanonicalEncode` arm, reference fixtures
- `crates/domain/src/artifact/mod.rs` — cross-aggregate `evolve` no-op for `CommentAnchored`
- `crates/domain/src/substrate/mod.rs` — cross-aggregate `evolve` arm for `CommentAnchored`
- `crates/application/src/lib.rs` — `EventWithMeta` + re-exports (`AnchorComment`, `CommentAnchored`, `CommentState`, `Span`, comment decide/evolve, `ProvenanceCausation`)
- `crates/application/src/ports/ledger.rs` — `append()` signature → `Vec<EventWithMeta>`
- `crates/application/src/projections/mod.rs` — register `comment` module + re-exports
- `crates/application/src/services/{mod,artifact_handler,command_handler}.rs` — `comment_handler` registration + `EventWithMeta` wrapping at append call sites
- `crates/application/src/testkit/{fakes,panic_adapters,conformance/ledger}.rs` — `EventWithMeta` migration (+ test-only `load_events_with_meta`)
- `crates/wire/src/lib.rs` — comment wire DTOs
- `crates/wire/tests/comment_wire.rs` — lifted to always-on round-trip tests
- `crates/wire/Cargo.toml` — removed transient `atdd_red` feature + test target
- `crates/adapters/src/pg/ledger.rs` — `CommentAnchored` handling + provenance in `build_metadata`
- `crates/adapters/tests/pg_ledger.rs` — `EventWithMeta` call-site migration
- `crates/web/src/components/{mod,convergence_panel,document_view,shell,command_palette,session_list_home}.rs` — comment UI + selection + `c` command (`Command.disabled`)
- `crates/web/src/routes.rs` — `post_comment`/`load_comments`/`preview_comment` server functions + serde payloads
- `crates/web/src/a11y_shell_keyflow_tests.rs` — one new `c`-command SSR test
- `crates/web/Cargo.toml` — `uuid` v5 + web-sys Selection/Range features
- `xtask/src/main.rs` — `EventWithMeta` call-site migration

**Deleted files:**
- `crates/domain/tests/comment_atdd_red.rs` — speculative ATDD scaffold (drifted from real APIs; superseded by permanent suites)
- `crates/application/tests/comment_atdd_red.rs` — speculative ATDD scaffold (superseded)
- `_bmad-output/test-artifacts/atdd-checklist-1-9-anchor-a-rich-markdown-comment-to-a-span-recorded-immutably.md` — transient ATDD checklist

## Change Log

- 2026-07-03: Implemented Story 1.9 — anchored rich-markdown comment system. Domain `value`+`comment` modules, `EventWithMeta` ledger-write migration (first real `ProvenanceCausation` population), comment handler with cross-aggregate anchor validation, `ArtifactComments` projection, wire DTOs, Pg `CommentAnchored` handling, and the Dioxus comment UI (composer/card/thread, Convergence Panel replacement, `c` shortcut, document selection + anchor highlight). Verified: `cargo test --workspace` 176 pass, `cargo test -p ideapot-web --features server` 9 pass, `cargo xtask verify` ALL GUARDS PASS (incl. wasm32 + clippy + golden mutant rejection). Status → review.
- 2026-07-03: Code review complete (Blind Hunter + Edge Case Hunter + Acceptance Auditor, cross-checked against source). 2 decision-needed (both resolved by user), 17 patch findings + 1 promoted from decision-needed = 18 patches applied, 3 deferred to `deferred-work.md`, 4 dismissed as false positives. Fixes: global `c` keyboard shortcut, `IdentityPort` wiring (replacing hardcoded actor), `DocumentView` listener-leak fix (use_hook), TreeWalker-based selection-offset computation (fixes repeated-text bug + rejects cross-block selections), click-to-scroll on comment cards, markdown toolbar, preview/load error surfacing, `text_position` server-side validation, `CommentPayload` W3C-selector forwarding, dead-prop removal, DRY empty-state string, formatted timestamps, provenance cause-event type filtering, and a distinct `DomainError::DuplicateComment` variant. Re-verified: `cargo test --workspace` 177 pass, `cargo xtask verify` ALL GUARDS PASS (incl. wasm32 + clippy + golden mutant rejection, golden vectors unchanged). Status → done.
