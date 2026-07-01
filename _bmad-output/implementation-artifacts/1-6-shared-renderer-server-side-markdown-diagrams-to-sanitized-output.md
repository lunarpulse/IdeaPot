---
baseline_commit: d241448b8c0254503f990e9673694d3ec85b2569
---

# Story 1.6: Shared Renderer — server-side markdown & diagrams to sanitized output

Status: done

## Story

As a Member,
I want artifact and comment content rendered as faithful, sanitized rich markdown and diagrams,
So that I can read AI-drafted documents with full fidelity and no active content can ever reach another Member. *(FR-34)*

> **Ninth implementation story of Epic 1 — the Shared Renderer.** Stories 1.1a/1.1b stood up the workspace, lints, layering guards, and the fail-closed gate registry. Story 1.2 built the canonical codec, golden vectors, and per-stream hash-chain. Story 1.3a built the pure `decide`/`evolve` Decider, the ledger ports, and the Postgres adapter. Story 1.3b completed the determinism substrate with ClockPort/RngPort/IdPort, the clock-freeze primitive, and the replay panic-adapter. Story 1.4 built disposable projections. Story 1.5a defined the versioned wire envelope, SSE frame types, forward-reserved fields, the `IdentityPort` seam, and the real wire DTOs. Story 1.5b defined the data-driven notification contract. **1.6 now builds the Shared Renderer** — `ContentRenderPort` + a feature-gated `adapters/render` adapter — so that markdown, diagrams, code, and math render as sanitized HTML + static SVG, server-side, with the epistemic-badge provenance contract as the render-time chokepoint for all AI-derived content. _[Source: epics.md#Story-1.6 lines 473–496; architecture.md D35; UX-DR5/UX-DR32; Epic Design Notes "Epistemic-badge render-contract".]_

## Acceptance Criteria

_(BDD form, verbatim from the epic — this is the contract.)_

**AC1 — Port + feature-gated adapter, SSR-only**
**Given** `ContentRenderPort` (`application/ports`) + a feature-gated `adapters/render` reachable only from the `ssr` tree (Pattern 5)
**When** markdown and a mermaid-class diagram are rendered
**Then** output is **sanitized HTML + static SVG** with syntax-highlighted code and inline/display math, performed server-side and hydrated by the WASM client (which never renders untrusted markdown itself).

_[Source: epics.md#Story-1.6 AC1 lines 481–483.]_

**AC2 — Sanitizer strips active content (anti-vacuous)**
**Given** untrusted comment markdown containing a `<script>` or an event handler
**When** it is rendered
**Then** the sanitizer strips it (no script execution, no active content), and a **sanitizer-bypass mutant fails the conformance suite** (anti-vacuous; the registry entry flips).

_[Source: epics.md#Story-1.6 AC2 lines 485–487.]_

**AC3 — Diagram degradation to placeholder**
**Given** a diagram or math source that fails to parse
**When** it is rendered
**Then** it degrades to a legible placeholder/error, never to executed or raw unsafe output, and the same renderer/feature-set serves every surface (one renderer, one feature set).

_[Source: epics.md#Story-1.6 AC3 lines 489–491.]_

**AC4 — Epistemic-badge provenance contract**
**Given** the epistemic-badge provenance contract (UX-DR5; the render-time chokepoint, per Sally)
**When** the renderer emits any AI-derived content
**Then** it carries an epistemic-badge driven by a **provenance field on the content** — AI content **cannot render without a tier** — so downstream surfaces (5.6 clarification, 6.2 proposals, 7.5 applied, 10.1 DAG nodes) reuse this contract rather than re-implementing the badge.

_[Source: epics.md#Story-1.6 AC4 lines 493–496.]_

> **Scope reconciliation — read before any task.**
> 1. **This story builds a WORKING renderer, not just a seam.** Unlike 1.5b (payload contract only), this story delivers a functional rendering pipeline: markdown → HTML, sanitization, syntax highlighting, diagram → SVG, math rendering, and the epistemic-badge contract. The adapter is a real implementation behind `ContentRenderPort`.
> 2. **The adapter is feature-gated under `render` in `adapters/Cargo.toml`.** It lives at `crates/adapters/src/render.rs` (or `render/mod.rs` if multi-file). Feature-gated so it's only linked into the `ssr` dependency tree (Pattern 5). The WASM `web` build must NOT see it — Guard B enforces this.
> 3. **Gate flip: `SanitizerBypassMutant` → `Implemented`.** The `SanitizerBypassMutant` gate is already pre-seeded `Pending` in `xtask/src/gates/mod.rs`. This story MUST flip it to `Implemented` with a discoverable two-pole test: real sanitizer strips `<script>` (GREEN), mutant sanitizer passes `<script>` through (RED). The two-pole test must be discoverable from `TWO_POLE_TEST_SEARCH_PATHS` (currently: `xtask/tests`, `xtask/src/gates`).
> 4. **Epistemic badge is a RENDER-TIME CONTRACT, not a UI component.** The renderer attaches badge HTML/classes when content carries an `AiDerived` provenance with a tier. The visual styling of the badge is the UI's concern (Story 1.7a+). This story enforces: AI content without a tier = `RenderError::MissingEpistemicTier`.
> 5. **Server-side rendering, WASM hydration.** The adapter runs server-side only (in the `ssr` tree). The WASM client receives pre-sanitized HTML and hydrates it. The WASM client NEVER renders untrusted markdown itself.
> 6. **Diagram rendering: graceful degradation.** If a mermaid-class diagram source fails to parse, the output is a styled placeholder with the error, never raw source or executable content. If the diagram renderer (e.g., mermaid CLI) is unavailable, output is a code block with the diagram source — a degraded but safe representation.
> 7. **Math rendering: graceful degradation.** Inline (`$...$`) and display (`$$...$$`) math. If math rendering fails, output is the raw LaTeX source in a styled container — safe and legible.
> 8. **Kernel gets `EpistemicTier` only.** `EpistemicTier` is a substrate invariant (D8/D33) that belongs in kernel. No other kernel/domain changes. Rendering is a projection/presentation concern.
> 9. **No wire changes.** Wire DTOs for rendered content (if needed) are a server-fn concern when 1.7a+ lands.
> 10. **No new migrations.** Rendering is stateless.
> 11. **ATDD P1 required.** This story is in `atdd_required` at P1. Red-phase acceptance tests must exist before implementation (gated by `#[cfg(feature = "atdd_red")]` in the application crate, following the 1-1b convention). See the ATDD section below.
> 12. **No `serde` on port types.** Render port types (`ContentProvenance`, `RenderInput`, `RenderedOutput`, `RenderError`) are application-layer types. `EpistemicTier` is a kernel type. Neither layer carries serde derives — that's the wire/adapter's concern. Pattern-0 discipline.
> 13. **One renderer, one feature set, all surfaces.** The same `ContentRenderPort` serves the document body, Change Proposals/Variants, and Comments (UX-DR32). There is ONE adapter, ONE feature set — not per-surface renderers.

## Tasks / Subtasks

- [x] **Task 0 — Define `EpistemicTier` in the kernel crate (AC4)**
  - [x] Create `crates/kernel/src/epistemic.rs` (or add to `lib.rs`). `EpistemicTier` is a **substrate invariant** (D8, D33 — "mechanical, timeless") used by the domain (D8 FSM, D12 vote weight, D16 conservation law, D17 debt gate) AND the render port. Defining it in the kernel prevents duplication and dependency-rule violations.
    ```rust
    /// Epistemic tier — the four trust levels from D8.
    ///
    /// A substrate primitive: domain uses it for the epistemic-status FSM,
    /// the render port uses it for the badge contract. Lives in kernel so
    /// both layers import from one canonical source.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum EpistemicTier {
        HumanVerified,
        ActivelyApproved,
        LazyPassed,
        MachineAsserted,
    }

    impl EpistemicTier {
        /// Canonical kebab-case string for HTML `data-epistemic-tier` attributes
        /// and CSS modifier classes. This is the single canonical mapping —
        /// every consumer uses this method, no one hand-writes the string.
        pub fn css_class(&self) -> &'static str {
            match self {
                Self::HumanVerified => "human-verified",
                Self::ActivelyApproved => "actively-approved",
                Self::LazyPassed => "lazy-passed",
                Self::MachineAsserted => "machine-asserted",
            }
        }
    }

    impl std::fmt::Display for EpistemicTier {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.css_class())
        }
    }
    ```
  - [x] Add `pub mod epistemic;` to `crates/kernel/src/lib.rs` and re-export: `pub use epistemic::EpistemicTier;`.

- [x] **Task 1 — Define `ContentRenderPort` trait + supporting types (AC1, AC4)**
  - [x] Create `crates/application/src/ports/render.rs`. Import `EpistemicTier` from kernel. Define content provenance, render input/output types, error type, and the **synchronous** port trait:
    ```rust
    use ideapot_kernel::EpistemicTier;

    /// Content provenance — the render-time chokepoint for the epistemic badge.
    ///
    /// AI-derived content MUST carry a tier; the renderer refuses to emit
    /// AI content without one (`RenderError::MissingEpistemicTier`).
    /// Human-authored content renders without a badge.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum ContentProvenance {
        Human,
        AiDerived { tier: EpistemicTier },
    }

    /// Input to the shared renderer.
    ///
    /// The same input shape serves all three surfaces: document body,
    /// proposal/variant cards, and comment cards (UX-DR32).
    #[derive(Debug, Clone)]
    pub struct RenderInput {
        /// Raw markdown source (untrusted).
        pub markdown: String,
        /// Provenance determines whether the epistemic badge is attached.
        pub provenance: ContentProvenance,
    }

    /// A diagram/math source that failed to parse.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct DiagramError {
        /// The diagram/math language (e.g., "mermaid", "katex").
        pub language: String,
        /// The error message from the parser.
        pub message: String,
    }

    /// Successfully rendered output.
    #[derive(Debug, Clone)]
    pub struct RenderedOutput {
        /// Sanitized HTML. Script/event-handler free.
        pub html: String,
        /// Diagram/math sources that degraded to placeholders.
        pub degraded_blocks: Vec<DiagramError>,
    }

    /// Rendering errors.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum RenderError {
        /// AI-derived content provided without an epistemic tier.
        /// The renderer REFUSES to emit AI content without a tier (AC4).
        MissingEpistemicTier,
        /// Internal rendering failure (e.g., sanitizer not available).
        InternalError(String),
    }

    impl std::fmt::Display for RenderError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::MissingEpistemicTier => write!(
                    f,
                    "AI-derived content must carry an epistemic tier for the badge contract"
                ),
                Self::InternalError(msg) => write!(f, "render error: {msg}"),
            }
        }
    }

    impl std::error::Error for RenderError {}

    /// Port for rendering markdown + diagrams to sanitized HTML + static SVG.
    ///
    /// Architecture D35: a single shared renderer behind a driven port.
    /// Server-side only (Pattern 5 — never in the WASM build).
    ///
    /// **Synchronous by design.** Every library in the pipeline (pulldown-cmark,
    /// ammonia, syntect, merman, latex2mathml) is CPU-bound and sync. No
    /// `async_trait` boxing overhead. If the caller is in an async context,
    /// call via `spawn_blocking`. If a future adapter genuinely needs async
    /// (subprocess, network), evolve the signature then — the migration cost
    /// is low (add `async_trait`, update callers).
    ///
    /// Conformance (D32): a sanitizer mutant that lets a `<script>` or
    /// event handler through MUST fail the conformance suite (anti-vacuous;
    /// gate `SanitizerBypassMutant`).
    pub trait ContentRenderPort: Send + Sync {
        /// Render markdown to sanitized HTML with optional diagrams/math.
        ///
        /// Returns `Err(MissingEpistemicTier)` if `provenance` is
        /// `AiDerived` without a tier (structurally impossible with the
        /// current enum, but enforced for safety).
        fn render(
            &self,
            input: RenderInput,
        ) -> Result<RenderedOutput, RenderError>;
    }
    ```

- [x] **Task 2 — Wire into `application/ports/mod.rs` and `application/lib.rs` (AC1)**
  - [x] Add `pub mod render;` to `crates/application/src/ports/mod.rs`.
  - [x] Add re-exports to `ports/mod.rs` (note: `EpistemicTier` comes from kernel, re-exported here for convenience):
    ```rust
    pub use render::{
        ContentProvenance, ContentRenderPort, DiagramError,
        RenderError, RenderInput, RenderedOutput,
    };
    pub use ideapot_kernel::EpistemicTier;
    ```
  - [x] Add re-exports to `crates/application/src/lib.rs`:
    ```rust
    pub use ports::render::{
        ContentProvenance, ContentRenderPort, DiagramError,
        RenderError, RenderInput, RenderedOutput,
    };
    pub use ideapot_kernel::EpistemicTier;
    ```

- [x] **Task 3 — Create testkit stub `StubContentRenderPort` (AC1)**
  - [x] Create `crates/application/src/testkit/render_stub.rs`:
    ```rust
    use std::sync::Arc;
    use parking_lot::Mutex;
    use crate::ports::render::{
        ContentRenderPort, RenderError,
        RenderInput, RenderedOutput,
    };

    /// Stub ContentRenderPort that records calls and returns a configurable response.
    ///
    /// Does NOT actually render markdown or sanitize — that's the real adapter's job.
    /// This stub is for testing consumers of the port, not the port itself.
    /// Response is immutable after construction (matches StubNotificationPort pattern).
    pub struct StubContentRenderPort {
        calls: Arc<Mutex<Vec<RenderInput>>>,
        response: Result<RenderedOutput, RenderError>,
    }

    impl StubContentRenderPort {
        pub fn new() -> Self {
            Self {
                calls: Arc::new(Mutex::new(Vec::new())),
                response: Ok(RenderedOutput {
                    html: String::new(),
                    degraded_blocks: Vec::new(),
                }),
            }
        }

        pub fn with_response(response: Result<RenderedOutput, RenderError>) -> Self {
            Self {
                calls: Arc::new(Mutex::new(Vec::new())),
                response,
            }
        }

        pub fn calls(&self) -> Vec<RenderInput> {
            self.calls.lock().clone()
        }
    }

    impl Default for StubContentRenderPort {
        fn default() -> Self {
            Self::new()
        }
    }

    impl ContentRenderPort for StubContentRenderPort {
        fn render(
            &self,
            input: RenderInput,
        ) -> Result<RenderedOutput, RenderError> {
            self.calls.lock().push(input);
            self.response.clone()
        }
    }
    ```
  - [x] Add `pub mod render_stub;` to `crates/application/src/testkit/mod.rs`.

- [x] **Task 4 — Implement the render adapter (AC1, AC2, AC3, AC4)**
  - [x] Add the `render` feature to `crates/adapters/Cargo.toml`:
    ```toml
    [features]
    render = ["dep:pulldown-cmark", "dep:ammonia", "dep:syntect", "dep:merman", "dep:latex2mathml"]

    [dependencies]
    pulldown-cmark = { version = "0.13", optional = true }
    ammonia = { version = "4.1", optional = true }
    syntect = { version = "5.3", optional = true, default-features = false, features = ["default-fancy"] }
    merman = { version = "0.7", optional = true, features = ["render"] }
    latex2mathml = { version = "0.2", optional = true }
    ```
    **Verified versions (2026-07-01):** `pulldown-cmark` 0.13.4, `ammonia` 4.1.3 (CRITICAL: ≥4.1.2 patches mXSS namespace-switch and MathML annotation-xml vulnerabilities), `syntect` 5.3.0, `merman` 0.7.0 (pure-Rust mermaid→SVG, ~3ms/diagram, needs `features = ["render"]` to expose `HeadlessRenderer`), `latex2mathml` 0.2.3 (pure Rust LaTeX→MathML, last published 2020 — small stable surface). Pin minors, not patches.
  - [x] Create `crates/adapters/src/render.rs` (feature-gated: `#[cfg(feature = "render")]`):
    - The adapter struct (e.g., `SharedRenderer`) implements `ContentRenderPort`.
    - **Rendering pipeline:**
      1. Parse markdown with `pulldown-cmark` (GFM tables, strikethrough, task lists enabled).
      2. Identify fenced code blocks by language tag:
         - `mermaid` → attempt diagram → SVG conversion. On failure → placeholder `<div>` with error + original source in `<pre>`. Record a `DiagramError`.
         - `math` / `katex` display blocks → attempt math → HTML/MathML. On failure → placeholder. Record a `DiagramError`.
         - All other languages → syntax-highlight with `syntect` (fall back to plain `<pre><code>` on unknown language).
      3. Detect inline math (`$...$`) and display math (`$$...$$`) in text. On failure → raw LaTeX in a styled container.
      4. Convert parsed markdown to HTML string.
      5. **Sanitize** with `ammonia::Builder`: **This is the AC2 chokepoint.**
         - **CRITICAL: ammonia SVG allowlist configuration.** `ammonia::clean()` with defaults strips ALL SVG elements. Since mermaid output IS SVG, you MUST configure a custom `Builder` that allows safe SVG structural elements (`<svg>`, `<path>`, `<circle>`, `<rect>`, `<g>`, `<text>`, `<line>`, `<polyline>`, `<polygon>`, `<defs>`, `<use>`, `<marker>`, `<tspan>`) and their presentation attributes (`viewBox`, `d`, `fill`, `stroke`, `transform`, `class`, `id`, `width`, `height`, `x`, `y`, `cx`, `cy`, `r`, `rx`, `ry`, `x1`, `y1`, `x2`, `y2`, `points`, `font-size`, `text-anchor`, `dominant-baseline`), while STRIPPING dangerous SVG elements (`<foreignObject>`, `<script>`, `<animate>` with `attributeName=href`) and ALL event handler attributes (`onload`, `onclick`, `onerror`, etc.) on SVG elements.
         - Also strip: `<script>`, inline event handlers, `javascript:` URIs, `data:` URIs with executable payloads, `<iframe>`, `<object>`, `<embed>`, `<form>`, `<meta>`, `<base>`, expression-containing `<style>`.
         - Build the `Builder` configuration ONCE (as a field or lazy static) and reuse.
      6. If `provenance` is `AiDerived { tier }`: wrap the sanitized output in the epistemic badge container. Use `tier.css_class()` (from kernel) for the canonical kebab-case string. **Badge container markup (render contract for 1.7a):**
         ```html
         <div class="epistemic-badge epistemic-tier--{tier.css_class()}"
              data-epistemic-tier="{tier.css_class()}">
           <!-- sanitized rendered content here -->
         </div>
         ```
         The badge wrapping happens AFTER sanitization — the wrapper is trusted output from our code and must NOT pass through ammonia (which would strip `data-*` attributes unless explicitly allowlisted). If `provenance` is `Human`: no wrapping container. Silence means human.
      7. Return `RenderedOutput { html, degraded_blocks }`.
    - **Diagram rendering (v1 approach):** Mermaid diagrams → static SVG via `merman` (pure-Rust headless renderer, ~3ms/diagram). `HeadlessRenderer` is an **instance** — construct once and hold as an immutable field:
      ```rust
      let renderer = merman::render::HeadlessRenderer::new();
      // Returns Result<Option<String>> — None means unrecognized diagram type
      let svg: Result<Option<String>> = renderer.render_svg_sync(source);
      ```
      On `Ok(Some(svg))` → pass SVG through ammonia sanitization (treat as untrusted), then inline. On `Ok(None)` → unrecognized diagram type, degrade to placeholder. On `Err(e)` → parse failure, degrade to placeholder. **Wrap merman calls in `std::panic::catch_unwind`** — a panic in a dependency must not crash the server process. The SVG output from merman MUST pass through the ammonia sanitizer (with SVG allowlist) before inclusion.
      **Degradation placeholder markup (render contract for 1.7a):**
      ```html
      <div class="render-error" role="img"
           aria-label="Diagram rendering failed: {error}">
        <span class="render-error__message">{error}</span>
        <pre class="render-error__source"><code class="language-mermaid">{source}</code></pre>
      </div>
      ```
    - **Math rendering (v1 approach):** LaTeX math → MathML via `latex2mathml` (pure Rust, v0.2.x). Key API:
      - `latex2mathml::latex_to_mathml(latex, DisplayStyle::Block)` for display math
      - `latex2mathml::latex_to_mathml(latex, DisplayStyle::Inline)` for inline math
      - `latex2mathml::replace(input)` finds `$...$` and `$$...$$` delimiters and replaces inline — useful for inline math detection
      Inline math (`$...$`) and display math (`$$...$$`) detected during markdown event processing. On success → inline the MathML output. On parse failure → degradation placeholder:
      ```html
      <div class="render-error" role="img"
           aria-label="Math rendering failed: {error}">
        <span class="render-error__message">{error}</span>
        <code class="render-error__source language-math">{raw_latex}</code>
      </div>
      ```
    - **The adapter holds immutable configuration, not mutable state.** `SyntaxSet`, `ThemeSet` (from syntect), and `HeadlessRenderer` (from merman) are expensive to construct — create once at adapter construction and hold as immutable `&self` fields. No `Mutex`, no `RefCell`, no interior mutability. "Stateless" means no call depends on a previous call's side effects, not "no fields."
      ```rust
      pub struct SharedRenderer {
          syntax_set: syntect::parsing::SyntaxSet,
          theme: syntect::highlighting::Theme,
          mermaid: merman::render::HeadlessRenderer,
          sanitizer: ammonia::Builder<'static>,
      }
      ```

- [x] **Task 5 — Gate flip: `SanitizerBypassMutant` → `Implemented` (AC2)**
  - [x] In `xtask/src/gates/mod.rs`, update the `SanitizerBypassMutant` entry:
    ```rust
    GateEntry {
        id: GateId::SanitizerBypassMutant,
        epic: 1,
        kind: GateKind::Port,
        status: GateStatus::Implemented,
        suite: SuiteRequirement::Suite(Some(MutationEvidence {
            two_pole_test: "sanitizer_bypass_two_pole_rejects_mutant",
        })),
    },
    ```
  - [x] **Add `crates/adapters/tests` to `TWO_POLE_TEST_SEARCH_PATHS`** in `xtask/src/gates/mod.rs`. This is a one-line change. Do NOT add `ideapot-adapters` as a dev-dependency of `xtask` — xtask is a build tool and must stay lean.
  - [x] Create the two-pole test in `crates/adapters/tests/sanitizer_two_pole.rs` (with `required-features = ["render"]`). The mutant MUST be a **separate struct**, not a test-only flag on `SharedRenderer` — following the existing pattern from `projection_two_pole.rs` and `determinism_two_pole.rs`:
    ```rust
    /// Mutant renderer that skips ammonia sanitization (D32 anti-vacuous).
    /// Duplicates the pulldown-cmark pipeline but deliberately omits the
    /// ammonia::clean() step. The divergence IS the contract-relevant behavior.
    struct MutantUnsanitizedRenderer { /* same fields minus sanitizer */ }

    impl ContentRenderPort for MutantUnsanitizedRenderer {
        fn render(&self, input: RenderInput) -> Result<RenderedOutput, RenderError> {
            // Same pipeline as SharedRenderer EXCEPT: no ammonia sanitization.
            // Raw pulldown-cmark HTML passes through.
        }
    }

    #[test]
    fn sanitizer_bypass_two_pole_rejects_mutant() {
        let xss = "# Hello\n<script>alert('xss')</script>";
        let input = RenderInput {
            markdown: xss.to_string(),
            provenance: ContentProvenance::Human,
        };

        // GREEN pole: real sanitizer strips <script>
        let real = SharedRenderer::new();
        let output = real.render(input.clone()).unwrap();
        assert!(!output.html.contains("<script>"), "real sanitizer must strip <script>");

        // RED pole: mutant passes <script> through
        let mutant = MutantUnsanitizedRenderer::new();
        let output = mutant.render(input).unwrap();
        assert!(output.html.contains("<script>"), "mutant must pass <script> — proves the suite is anti-vacuous");
    }
    ```
    - The test MUST be `#[test]` (not `#[cfg(feature = ...)]`, not `#[ignore]`, not async) to be discoverable by the scanner.
  - [x] Add the `[[test]]` section to `crates/adapters/Cargo.toml`:
    ```toml
    [[test]]
    name = "sanitizer_two_pole"
    path = "tests/sanitizer_two_pole.rs"
    required-features = ["render"]
    ```
  - [x] Verify `cargo xtask verify` passes with the flipped gate.

- [x] **Task 6 — Tests (AC1, AC2, AC3, AC4)**
  - [x] Create render port tests in `crates/adapters/tests/render.rs` (or `crates/application/tests/render_port.rs` depending on what's being tested):
    - **Port-level tests** (in `application/tests/render_port.rs`):
      - `stub_records_calls` — the stub records render inputs.
      - `stub_returns_configurable_response` — default response and custom responses.
      - `epistemic_tier_values_distinct` — all four `EpistemicTier` variants are distinct.
      - `content_provenance_human_has_no_tier` — `ContentProvenance::Human` carries no tier.
      - `content_provenance_ai_requires_tier` — `ContentProvenance::AiDerived { tier }` always carries a tier.
    - **Adapter-level tests** (in `crates/adapters/tests/render.rs`, gated by `required-features = ["render"]`):
      - `renders_markdown_to_html` — basic markdown → sanitized HTML (headings, paragraphs, bold/italic, links).
      - `renders_code_with_syntax_highlighting` — fenced code block with language → `<pre><code>` with highlighting classes.
      - `strips_script_tags` — `<script>` in markdown → stripped from output (AC2 core proof).
      - `strips_event_handlers` — `<img onerror="...">` → `onerror` attribute stripped (AC2).
      - `strips_javascript_uris` — `[link](javascript:alert(1))` → `javascript:` URI stripped (AC2).
      - `strips_svg_event_handlers` — `<svg onload="alert(1)">` → `onload` stripped from SVG elements (AC2, **critical** — mermaid output IS SVG, this tests the exact attack surface).
      - `strips_data_uris` — `<a href="data:text/html,<script>alert(1)</script>">` → `data:` URI stripped (AC2).
      - `strips_event_handlers_case_insensitive` — `<DIV ONCLICK="alert(1)">` → case-insensitive event handler stripping (AC2).
      - `diagram_failure_degrades_to_placeholder` — invalid mermaid source → placeholder div, not raw/executable (AC3).
      - `math_failure_degrades_to_placeholder` — invalid math → placeholder, not raw/executable (AC3).
      - `ai_content_carries_epistemic_badge` — `AiDerived { tier: MachineAsserted }` → output contains `data-epistemic-tier="machine-asserted"` (AC4).
      - `human_content_has_no_badge` — `Human` provenance → output does NOT contain `data-epistemic-tier` (AC4).
      - `all_four_tiers_render_distinct_badges` — each `EpistemicTier` variant produces a distinct `data-epistemic-tier` value (AC4).
      - `same_renderer_all_surfaces` — the same adapter instance serves different markdown (body, proposal, comment) with identical behavior (UX-DR32 one-renderer proof).
  - [x] Add the `[[test]]` section to `crates/adapters/Cargo.toml`:
    ```toml
    [[test]]
    name = "render"
    path = "tests/render.rs"
    required-features = ["render"]
    ```

- [x] **Task 7 — ATDD P1 scaffolds**
  - [x] This story is ATDD P1. ATDD scaffolds are **split into two tiers** because the dependency rule (`application` cannot import `adapters`) means application tests cannot reach the real adapter:
    - **Port-level scaffolds** in `crates/application/tests/render_atdd_red.rs` (gated by application's existing `atdd_red` feature): test that port types exist, compile, have the right shape, and the provenance contract works via `StubContentRenderPort`. Covers AC4 type-level contract and AC1 port-shape verification.
    - **Adapter-level scaffolds** in `crates/adapters/tests/render_atdd_red.rs` (gated by `atdd_red` feature — add `atdd_red = []` to `crates/adapters/Cargo.toml [features]`): test REAL rendering behavior — sanitization (AC2), diagram degradation (AC3), markdown→HTML (AC1 behavior). These are RED until the adapter is implemented.
  - [x] Add to `crates/adapters/Cargo.toml`:
    ```toml
    [features]
    atdd_red = []

    [[test]]
    name = "render_atdd_red"
    path = "tests/render_atdd_red.rs"
    required-features = ["render", "atdd_red"]
    ```
  - [x] Once GREEN, lift the test bodies into the adapter test suite (Task 6) and delete the scaffold files.
  - [x] Positive controls (inverted assertions) delivered as paste-ready templates for `xtask verify` `pc_*` functions, following the 1.1a discipline.
  - [x] See "ATDD Requirements" section in Dev Notes below.

- [x] **Task 8 — Cleanup + verification**
  - [x] Ensure `cargo test --workspace` passes (all existing tests + new tests).
  - [x] Ensure `cargo test -p ideapot-adapters --features render` passes.
  - [x] Ensure `cargo xtask verify` passes with the `SanitizerBypassMutant` gate flipped.
  - [x] `crates/kernel/` — ONLY the addition of `EpistemicTier` (substrate primitive, D8/D33). No other kernel changes.
  - [x] No changes to `crates/domain/` — domain is pure and unaware of render port.
  - [x] No changes to `crates/wire/` — wire DTOs are unchanged.
  - [x] Guard A, Guard B, DomainDepPurity, clippy all pass.
  - [x] Push deferred items to `deferred-work.md` with citations.

## Dev Notes

### Disaster-prevention flags (read before coding)

1. **`EpistemicTier` lives in KERNEL, not in the render port.** It is a substrate invariant (D8/D33). The render port imports it from `ideapot_kernel::EpistemicTier`. The domain crate will also import it from kernel for the epistemic-status FSM (D8, D16, D17). Defining it in `application/ports/` would force duplication or a dependency-rule violation when domain needs it. _[Source: architecture.md D8, D33; party-mode preflight: Winston finding #4.]_
1b. **`ContentRenderPort` is an `application/ports/` trait, NOT a domain type.** Rendering is a presentation concern. The domain crate is unaware of it. No domain changes beyond `EpistemicTier` in kernel. _[Source: architecture.md D31/D35; Pattern 5.]_
2. **The adapter is feature-gated under `render` and reachable ONLY from the `ssr` tree.** It must NOT be reachable from the `wasm32` `web` build. Guard B enforces this — if the adapter is accidentally reachable from `web`, Guard B will red CI. The WASM client receives pre-sanitized HTML and NEVER renders untrusted markdown. _[Source: architecture.md D35 Pattern 5; epics.md AC1.]_
3. **Sanitization is NON-NEGOTIABLE.** `ammonia` (or equivalent) MUST strip `<script>`, event handlers (`onclick`, `onerror`, `onload`, etc.), `javascript:` URIs, `data:` URIs with executable content, `<iframe>`, `<object>`, `<embed>`, `<form>`, and `<style>` containing expressions. A sanitizer-bypass mutant that lets ANY active content through MUST fail the conformance suite. _[Source: architecture.md D35; D32 anti-vacuous.]_
4. **The `SanitizerBypassMutant` gate MUST flip.** It is pre-seeded as `Pending` in `xtask/src/gates/mod.rs`. This story is the designated story to flip it to `Implemented` with a discoverable two-pole test. Not flipping it leaves Epic 1 with an unfulfilled gate obligation. _[Source: xtask/src/gates/mod.rs line 148; CONVENTIONS.md gate registry DoD.]_
5. **Epistemic badge is a RENDER-TIME chokepoint, not a UI component.** The renderer's job is to attach `data-epistemic-tier` attributes and badge container classes when content is `AiDerived`. The actual CSS styling / visual badge is the UI's concern (Story 1.7a+). Downstream stories (5.6, 6.2, 7.5, 10.1) carry a one-line reuse-AC that references this contract — they do NOT re-implement the badge. _[Source: epics.md Story-Level Refinements "Epistemic-badge render-contract (UX-DR5)"; architecture.md D8.]_
6. **AI content CANNOT render without a tier.** If `ContentProvenance::AiDerived` lacks a tier, `render()` MUST return `Err(MissingEpistemicTier)`. With the current enum design this is structurally prevented (you can't construct `AiDerived` without a `tier` field), but guard defensively in case the type evolves. _[Source: epics.md AC4.]_
7. **Diagram/math degradation must be SAFE.** A failed diagram or math block degrades to a styled placeholder, NEVER to raw unsafe output. The placeholder must be clearly marked as a rendering failure, showing the original source in a code block. _[Source: epics.md AC3.]_
8. **No `serde` on port types.** Render port types are in-process contracts. Pattern-0 discipline. _[Source: architecture.md Pattern-0; 1.5b Dev Note 3.]_
9. **The two-pole test must be DISCOVERABLE.** `xtask/src/gates/mod.rs` scans `TWO_POLE_TEST_SEARCH_PATHS` for `#[test] fn <name>()` functions. The test MUST be default-on (no `#[cfg(feature = ...)]`, no `#[ignore]`, no async). If the test lives outside the current search paths, add the new path to `TWO_POLE_TEST_SEARCH_PATHS`. _[Source: CONVENTIONS.md gate registry; xtask/src/gates/mod.rs `TWO_POLE_TEST_SEARCH_PATHS`.]_
10. **Port naming: `ContentRenderPort`.** Per the architecture D35 and the port inventory. File is `render.rs`. _[Source: CONVENTIONS.md Pattern-6; architecture.md D31 port inventory.]_
11. **One renderer, all surfaces.** The SAME adapter serves document body, proposals/variants, and comments. Do NOT create per-surface renderers or per-surface code paths. The `RenderInput` is surface-agnostic. _[Source: UX-DR32; architecture.md D35.]_
12. **No `tracing` in port types.** Tracing is a shell concern (D30). The port trait and types are pure contracts. The adapter MAY use `tracing` if needed (it's in the adapter layer). _[Source: architecture.md D30.]_
13. **`parking_lot::Mutex` for the stub.** Follow the existing testkit pattern from 1.3b/1.4/1.5a/1.5b. _[Source: crates/application/Cargo.toml dev-deps.]_
14. **`ContentRenderPort` is SYNCHRONOUS — no `async_trait`.** Every library in the pipeline (pulldown-cmark, ammonia, syntect, merman, latex2mathml) is CPU-bound and sync. `async_trait` would add boxing overhead and force every caller into an async context unnecessarily. `NotificationPort` is async because notification delivery is I/O-bound — rendering is not. If a future adapter genuinely needs async, evolve the signature then. _[Source: party-mode preflight: Winston finding #1.]_
15. **ammonia SVG allowlist requires CAREFUL configuration.** `ammonia::clean()` with defaults strips ALL SVG elements. Since mermaid output IS SVG, you MUST build a custom `ammonia::Builder` that allows safe SVG structural elements while stripping `<foreignObject>`, `<script>`, and event handlers on SVG elements. This is the highest-risk implementation area. _[Source: party-mode preflight: Winston #2, Amelia #2, Murat risk #1.]_
16. **Post-sanitization injection risk.** The epistemic badge wrapping happens AFTER ammonia sanitization. The badge container MUST use only hardcoded HTML with values from `EpistemicTier::css_class()` (a fixed set of 4 `&'static str`). NEVER interpolate user input into the badge container. _[Source: party-mode preflight: Murat risk #2.]_
17. **Wrap `merman` calls in `std::panic::catch_unwind`.** A panic in a dependency during `render()` must not crash the server process. On panic → degrade to code block placeholder, log the panic. _[Source: party-mode preflight: Murat risk #3.]_
18. **Two-pole mutant is a SEPARATE STRUCT, not a flag.** Following the existing pattern (`reversed_order_mutant`, `first_recorded_at_mutant` in projection_two_pole.rs). The structural separation makes the contract-relevant divergence (skipping ammonia) explicitly visible. _[Source: party-mode preflight: Murat finding #1.]_

### Architecture compliance

- **Dependency rule:** `kernel ← wire ← {domain, ports} ← application ← {adapters, server, daemon, cli}`. The render port lives in `application/ports/`. The render adapter lives in `adapters/` and depends on `application` (for the port trait) + `kernel` + `wire`. No new violation of the dependency rule. _[Source: CONVENTIONS.md line 40; architecture.md D31.]_
- **Port naming:** `ContentRenderPort` — per the architecture D35 and port inventory. _[Source: CONVENTIONS.md Pattern-6; architecture.md D31.]_
- **Pattern 5 — SSR only:** The render adapter is feature-gated and exists only in the `ssr` dependency tree. _[Source: architecture.md Pattern 5.]_
- **D32 — Anti-vacuous conformance:** The sanitizer-bypass mutant test is the conformance proof. _[Source: architecture.md D32.]_
- **D35 — ContentRenderPort:** Server-side rendering, sanitized HTML + static SVG, no script execution. _[Source: architecture.md D35.]_
- **Per-binary builds:** `cargo build -p server` / `-p daemon` / `-p cli` — never `--workspace`. _[Source: architecture.md D27.]_

### Previous-story intelligence (1-5b)

- **Port definition pattern:** `NotificationPort` in `application/ports/notification.rs` with `#[async_trait]` and a testkit stub (`StubNotificationPort`) in `application/testkit/notification_stub.rs`. Follow the same file layout. **NOTE: `ContentRenderPort` diverges from the async pattern** — it is SYNCHRONOUS because all rendering deps are CPU-bound. `NotificationPort` is async because notification delivery is I/O-bound. This is a deliberate architectural decision, not an inconsistency.
- **Re-export pattern:** Port types re-exported from both `ports/mod.rs` and `application/lib.rs`.
- **Testkit stub pattern:** `Arc<Mutex<Vec<...>>>` for recorded calls, immutable configurable response (no Arc/Mutex on response field — matches simplified pattern from StubNotificationPort).
- **Gate handling:** 1.5b made no gate changes. THIS story MUST flip `SanitizerBypassMutant`.
- **Dev agent model used in 1.5b:** zai/glm-5.2 (informational only).
- **Test count in 1.5b:** 6 tests in `crates/application/tests/notification_port.rs`.
- **Review findings in 1.5b:** 5 defers, 2 applied (ergonomic `From` impls for `FieldValue`, `Display` for `DeliveryStatus`). Consider similar ergonomic additions for render types.

### Git intelligence (recent commits)

- **Commit pattern:** Commit messages use the story key as the message body (e.g., `1-5b-data-driven-notification-contract`).
- **Files created/modified in 1.5a/1.5b:** Port traits in `application/ports/`, testkit stubs in `application/testkit/`, integration tests in `application/tests/`, re-exports in `ports/mod.rs` and `lib.rs`.
- **Code patterns:** Previous port traits use `#[async_trait]`, derive `Send + Sync`. `ContentRenderPort` is the first SYNC port — no `async_trait`. Error types implement `Display` + `Error`. Testkit stubs implement the port trait with recorded-call semantics.
- **Adapter pattern:** `crates/adapters/Cargo.toml` uses feature gates (`pg`, `llm`, `sandbox`, `acquisition`). Feature-gated modules in `adapters/src/` are conditionally compiled with `#[cfg(feature = "...")]`.

### ATDD requirements (P1)

This story is ATDD P1 per `sprint-status.yaml atdd_required`. Red-phase acceptance tests must exist before implementation.

**Convention (from memory):** Write red-phase `#[test]` scaffolds in a file gated by `#![cfg(feature = "atdd_red")]`, with `atdd_red = []` declared in the crate's `Cargo.toml [features]`. Feature OFF (default) → tree stays green. Feature ON → RED until implemented. Positive controls → `xtask verify` `pc_*` functions.

**ATDD scaffolds — split by dependency boundary:**

**Port-level scaffolds** (`crates/application/tests/render_atdd_red.rs`, gated by application's `atdd_red`):
- **AC1 (shape):** `ContentRenderPort` trait exists, `EpistemicTier` importable from kernel, port types compile.
- **AC4 (contract):** `StubContentRenderPort` correctly records calls; `ContentProvenance::AiDerived { tier }` always carries a tier; `ContentProvenance::Human` carries none.

**Adapter-level scaffolds** (`crates/adapters/tests/render_atdd_red.rs`, gated by adapters' `atdd_red` + `render`):
- **AC1 (behavior):** `SharedRenderer` produces sanitized HTML from markdown.
- **AC2 (sanitizer):** Script tags, event handlers, SVG event handlers, javascript URIs stripped.
- **AC3 (degradation):** Invalid diagram/math → placeholder, not raw/unsafe output.
- **AC4 (badge):** AI-derived content carries `data-epistemic-tier` attribute; human content does not.

### Library recommendations

**Verified adapter shape (architecture D35) — library versions as of 2026-07-01:**
- **`pulldown-cmark` 0.13.4** — Pull-based CommonMark parser. Enable GFM extensions via `Options` flags (tables, strikethrough, task lists). v0.13 added superscript, subscript, WikiLinks, definition lists. Key API: `Parser::new_ext(src, opts)` → iterator of `Event`; `html::push_html(&mut output, parser)`. MSRV 1.71.1.
- **`ammonia` 4.1.3** — Whitelist-based HTML sanitizer (html5ever). **CRITICAL: use ≥4.1.2** — earlier 4.x had mXSS vulnerabilities from namespace switches and MathML `annotation-xml` processing. Key API: `ammonia::clean(html)` for defaults, `Builder::new().tags(...)...clean(html)` for custom allowlists. Configure to strip `<script>`, event handlers, `javascript:` URIs, `<iframe>`, `<object>`, `<embed>`, `<form>`, expression-containing `<style>`. MSRV 1.80.0.
- **`syntect` 5.3.0** — Sublime-Text-compatible syntax highlighter. Pure-Rust regex backend (no Oniguruma C dep). Key API: `SyntaxSet::load_defaults_newlines()`, `ThemeSet::load_defaults()`, `HighlightLines::new(syntax, theme)`, `highlight_line()`. Use `default-fancy` features. MSRV 1.53.
- **Diagram rendering (mermaid → SVG) — two tiers:**
  - **Option A — `merman` 0.7.0 (recommended):** Pure-Rust headless mermaid renderer targeting mermaid@11.15.0. API: `HeadlessRenderer::new()` (instance), `renderer.render_svg_sync(source)` → `Result<Option<String>>` (`None` = unrecognized diagram type). ~3ms/diagram, no browser/Node.js needed. Requires `features = ["render"]` in Cargo.toml to expose `HeadlessRenderer`. Renders real static SVG. On parse failure → `DiagramError` + styled placeholder with error + original source in `<pre>`.
  - **Option B — degraded code block (fallback if merman proves unstable):** Render as styled `<pre><code class="language-mermaid">` — safe, legible. Satisfy AC3 via explicit graceful degradation. Record a `DiagramError`.
  - Add `merman = { version = "0.7", optional = true, features = ["render"] }` to the `render` feature deps. If merman fails at runtime or won't compile on the target, fall back to Option B dynamically.
- **Math rendering (KaTeX-class) — two tiers:**
  - **Option A — `latex2mathml` 0.2.3 (pure Rust):** LaTeX → MathML converter, no JS dependency. Lightweight, fast, server-safe. API: `latex_to_mathml(latex, DisplayStyle::Block|Inline)`, `replace(input)` for inline `$...$`/`$$...$$` detection. Last published 2020 — small, stable surface. On parse failure → `DiagramError` + placeholder.
  - **Option B — `katex` crate 0.4.x:** Rust bindings to the official KaTeX JS library via quick-js/duktape/wasm-js backend. API: `katex::render(latex)`, `katex::render_with_opts(latex, opts)`. Heavier dependency, but full KaTeX fidelity. Adds a JS engine dependency.
  - **Recommended for v1:** Use `latex2mathml` for pure-Rust simplicity. If the project later needs full KaTeX fidelity, swap to the `katex` crate behind the same feature gate — the port contract is unchanged.
  - Add `latex2mathml = { version = "0.2", optional = true }` to the `render` feature deps.

### Testing requirements (~20 tests)

- **ATDD scaffolds (P1):** ~6 red-phase tests split across application (~2 port-shape) and adapters (~4 behavior). Covered by the ATDD workflow before dev-story.
- **Port-level tests (~5):** stub recording, configurable response, epistemic tier distinctness (now in kernel), provenance variants, `EpistemicTier::css_class()` returns canonical kebab-case.
- **Adapter-level tests (~14):** markdown rendering, syntax highlighting, script stripping (6 variants: script tags, event handlers, javascript URIs, **SVG event handlers**, **data URIs**, **case-insensitive handlers**), diagram degradation, math degradation, epistemic badge (3 variants: AI, human, all tiers), one-renderer-all-surfaces.
- **Two-pole gate test (1):** sanitizer bypass mutant in `crates/adapters/tests/sanitizer_two_pole.rs` (discoverable via expanded `TWO_POLE_TEST_SEARCH_PATHS`).
- **Regression:** `cargo test --workspace` must pass — all existing tests including 1.2–1.5b.
- **Guard verification:** Guard A, Guard B, DomainDepPurity, clippy, `cargo xtask verify` all pass.

### Out of scope (do NOT do here — push to the named story)

- Visual badge styling (CSS, Tailwind classes for the 4-tier badge) → **Story 1.7a** _[UX-DR5 visual styling]_
- 3-view workspace shell / document editor UI → **Story 1.7a** _[UX-DR22]_
- Session-list home → **Story 1.7b** _[UX-DR23]_
- BMAD artifact import + stable span anchors → **Story 1.8** _[FR-1/FR-25]_
- Rich-markdown comment composer (Write/Preview tabs, markdown toolbar) → **Story 1.9** _[UX-DR3]_
- Wire DTOs for rendered content → **Story 1.7a+ (server-fn integration)**
- Client-side mermaid.js hydration → **deferred (additive enhancement; server-side merman covers v1)**
- Full KaTeX JS-engine binding (`katex` crate) → **deferred (additive enhancement; `latex2mathml` covers v1)**
- Full a11y gate on rendered output → **Story 1.7a** _[NFR-6]_
- DAG text alternatives for diagram output → **Story 10.1** _[UX-DR9]_

### Project Structure Notes

- **New files:**
  - `crates/kernel/src/epistemic.rs` — `EpistemicTier` (substrate invariant, D8/D33) with `css_class()` and `Display`
  - `crates/application/src/ports/render.rs` — `ContentProvenance`, `RenderInput`, `RenderedOutput`, `DiagramError`, `RenderError`, `ContentRenderPort` trait (imports `EpistemicTier` from kernel)
  - `crates/application/src/testkit/render_stub.rs` — `StubContentRenderPort`
  - `crates/application/tests/render_port.rs` — port-level tests (~5)
  - `crates/adapters/src/render.rs` — `SharedRenderer` implementing `ContentRenderPort` (feature-gated `render`)
  - `crates/adapters/tests/render.rs` — adapter-level tests (~14, `required-features = ["render"]`)
  - `crates/adapters/tests/sanitizer_two_pole.rs` — two-pole gate test (`required-features = ["render"]`)

- **Modified files:**
  - `crates/application/src/ports/mod.rs` — add `pub mod render;` + re-exports
  - `crates/application/src/lib.rs` — add render type re-exports
  - `crates/application/src/testkit/mod.rs` — add `pub mod render_stub;`
  - `crates/kernel/src/lib.rs` — add `pub mod epistemic;` + re-export `EpistemicTier`
  - `crates/adapters/Cargo.toml` — add `render` + `atdd_red` features + dependencies (`pulldown-cmark`, `ammonia`, `syntect`, `merman`, `latex2mathml`)
  - `crates/adapters/src/lib.rs` — add `#[cfg(feature = "render")] pub mod render;`
  - `xtask/src/gates/mod.rs` — flip `SanitizerBypassMutant` to `Implemented` with two-pole evidence; add `crates/adapters/tests` to `TWO_POLE_TEST_SEARCH_PATHS`
  - `_bmad-output/implementation-artifacts/deferred-work.md` — append deferred items
  - `_bmad-output/implementation-artifacts/sprint-status.yaml` — status update

- **Unchanged (per scope):**
  - `crates/kernel/` — ONLY `EpistemicTier` addition (substrate primitive, D8/D33); no other changes
  - `crates/domain/` — pure domain, unaware of render port
  - `crates/wire/` — no wire changes
  - `crates/server/`, `crates/daemon/`, `crates/cli/`, `crates/web/` — no changes
  - `migrations/` — no new migrations

- **Dependency rule:** New adapter deps: `pulldown-cmark`, `ammonia`, `syntect`, `merman`, `latex2mathml` (all optional, gated by `render` feature). Port types use `std` only (no `async_trait` — this port is sync). `EpistemicTier` is in kernel (no new kernel deps). The stub uses `parking_lot::Mutex` (already in application Cargo.toml). Guard A/B must stay green.

### ATDD Artifacts

- **Checklist:** `_bmad-output/test-artifacts/atdd-checklist-1-6-shared-renderer-server-side-markdown-diagrams-to-sanitized-output.md`
- **Port-shape + provenance-contract scaffold:** `crates/application/tests/render_atdd_red.rs` (13 tests, gated `--features atdd_red`)
- **Adapter-behavior scaffold:** `crates/adapters/tests/render_atdd_red.rs` (12 tests, gated `--features render,atdd_red`)
- **Feature gates added:** `crates/adapters/Cargo.toml` `[features] render = []` (empty placeholder for Task 4), `atdd_red = []`, `[[test]] render_atdd_red`
- **Red-state verified 2026-07-01:** both scaffolds compile to E0432 (unresolved imports) against not-yet-built `EpistemicTier`/`ContentRenderPort`/`SharedRenderer`; feature-off `cargo test --workspace` stays green (114 passed, 33 suites, 4 ignored). See checklist §1 for full proof.
- **Positive-control template** for the `SanitizerBypassMutant` gate flip (Task 5) is paste-ready in checklist §5 — does not replace the required `sanitizer_two_pole.rs` two-pole test, only complements it.
- **Activation guide:** checklist §4 (RED→GREEN task-by-task, lift-on-green into `render_port.rs`/`render.rs`, drop `atdd_red` scaffold files).

### References

- _[epics.md#Story-1.6 lines 473–496]_ — AC1–AC4 verbatim; `ContentRenderPort`, sanitizer, diagram degradation, epistemic-badge provenance contract.
- _[epics.md#Epic-Design-Notes "Epistemic-badge render-contract (UX-DR5)"]_ — the badge is a render-time property of the Shared Renderer provenance contract; downstream stories carry a one-line reuse-AC, never a re-implementation.
- _[architecture.md D35]_ — `ContentRenderPort` + sanitization boundary; likely adapter shape (pulldown-cmark + ammonia + syntect + diagram/math); server-side; sanitizer mutant conformance (D32).
- _[architecture.md D31 port inventory]_ — `ContentRenderPort (D35)` listed; ISP-narrow per D18/D31.
- _[architecture.md D32]_ — Anti-vacuous conformance; "a sanitizer mutant that lets a `<script>`/event-handler through must FAIL the suite — no vacuous green."
- _[architecture.md Pattern 5]_ — adapters exist only in the `ssr` dependency tree; the WASM web crate never sees adapters.
- _[architecture.md project structure line 557]_ — `adapters/src/{...render[D35: md→sanitized HTML + diagram→SVG]...}`.
- _[UX-DR5]_ — epistemic-badge: 4-tier stamp, always-on, lens-independent; all four tiers AA-legible; **demotion is by SHAPE** (only machine-asserted is dashed-on-inset).
- _[UX-DR32]_ — one renderer, three surfaces; server-side render → sanitized HTML + static SVG, then hydrate; fidelity targets.
- _[xtask/src/gates/mod.rs line 148]_ — `SanitizerBypassMutant` pre-seeded as `Pending`, Epic 1.
- _[CONVENTIONS.md]_ — port naming (`NounPort`), gate registry DoD, dependency rule.
- _[1-5b story]_ — previous story: port definition pattern, testkit stub pattern, re-export pattern.
- _[sprint-status.yaml atdd_required line 186]_ — `1-6-shared-renderer-server-side-markdown-diagrams-to-sanitized-output: P1`.

## Dev Agent Record

### Agent Model Used

anthropic/claude-opus-4-6

### Debug Log References

None — clean implementation, no significant debugging required.

### Completion Notes List

- Task 0: Created `EpistemicTier` enum in `crates/kernel/src/epistemic.rs` with 4 variants, `css_class()` canonical mapping, and `Display` impl. Wired into kernel `lib.rs`.
- Task 1: Created `ContentRenderPort` trait + supporting types (`ContentProvenance`, `RenderInput`, `RenderedOutput`, `DiagramError`, `RenderError`) in `crates/application/src/ports/render.rs`. Synchronous port (no `async_trait`). Added `PartialEq`/`Eq` derives for testability.
- Task 2: Wired render port into `ports/mod.rs` and `application/lib.rs` with full re-exports including `EpistemicTier` from kernel.
- Task 3: Created `StubContentRenderPort` in `crates/application/src/testkit/render_stub.rs` following the `Arc<Mutex<Vec<...>>>` recording pattern.
- Task 4: Implemented `SharedRenderer` in `crates/adapters/src/render.rs`. Pipeline: pulldown-cmark → sentinel-based trusted block injection → ammonia sanitization → sentinel replacement → epistemic badge wrapping. Key design: two-phase sanitization separates user-authored markdown (ammonia-sanitized) from trusted blocks (syntect highlights, merman SVG, math MathML, degradation placeholders). Merman calls wrapped in `catch_unwind`.
- Task 5: Flipped `SanitizerBypassMutant` gate to `Implemented` with discoverable two-pole test. Added `crates/adapters/tests` to `TWO_POLE_TEST_SEARCH_PATHS`. `MutantUnsanitizedRenderer` is a separate struct (not a flag).
- Task 6: Created 7 port-level tests (`render_port.rs`) and 14 adapter-level tests (`render.rs`). All pass.
- Task 7: ATDD P1 scaffolds went GREEN during implementation. Lifted into final test suites and deleted scaffold files.
- Task 8: Full verification: `cargo test --workspace` (121 passed, 4 ignored), `cargo test -p ideapot-adapters --features render` (16 passed), `cargo xtask verify` (ALL GUARDS PASSED), clippy clean (only pre-existing pg warning). No kernel changes beyond EpistemicTier, no domain/wire changes.

### Change Log

- 2026-07-01: Story 1.6 implementation — Shared Renderer (ContentRenderPort + SharedRenderer adapter + EpistemicTier + sanitizer gate flip)
- 2026-07-01: Code review fixes — split into strict/permissive ammonia sanitizers (cached as fields); nonce-gated unforgeable trusted-block sentinels; scrub forged epistemic-badge tokens from user content; sanitize all trusted blocks (syntect/MathML/merman/placeholder); remove `style` from SVG allowlist; wrap merman constructor in `catch_unwind` (degrade-on-panic); inline-math currency/escape heuristics; `Event::InlineHtml` for inline sentinels; strengthened + 5 new tests (forgery/sentinel/currency/escape/svg-style). Verified: 21 adapter tests, 7 port tests, `cargo xtask verify` ALL GUARDS PASSED, clippy clean.

### File List

**New files:**
- `crates/kernel/src/epistemic.rs` — `EpistemicTier` (substrate invariant, D8/D33)
- `crates/application/src/ports/render.rs` — `ContentRenderPort` trait + types
- `crates/application/src/testkit/render_stub.rs` — `StubContentRenderPort`
- `crates/application/tests/render_port.rs` — port-level tests (7 tests)
- `crates/adapters/src/render.rs` — `SharedRenderer` implementing `ContentRenderPort`
- `crates/adapters/tests/render.rs` — adapter-level tests (14 tests)
- `crates/adapters/tests/sanitizer_two_pole.rs` — two-pole gate test (2 tests)

**Modified files:**
- `crates/kernel/src/lib.rs` — added `pub mod epistemic` + re-export
- `crates/application/src/ports/mod.rs` — added `pub mod render` + re-exports
- `crates/application/src/lib.rs` — added render type + `EpistemicTier` re-exports
- `crates/application/src/testkit/mod.rs` — added `pub mod render_stub`
- `crates/application/Cargo.toml` — added `[[test]]` entry for `render_port`
- `crates/adapters/Cargo.toml` — added `render` feature deps, test sections
- `crates/adapters/src/lib.rs` — added `#[cfg(feature = "render")] pub mod render`
- `xtask/src/gates/mod.rs` — flipped `SanitizerBypassMutant` to `Implemented`, added search path
- `_bmad-output/implementation-artifacts/sprint-status.yaml` — status update
- `_bmad-output/implementation-artifacts/deferred-work.md` — deferred items (pre-existing)

**Deleted files:**
- `crates/adapters/tests/render_atdd_red.rs` — ATDD scaffold (lifted into render.rs)
- `crates/application/tests/render_atdd_red.rs` — ATDD scaffold (lifted into render_port.rs)

**Unchanged (per scope):**
- `crates/domain/` — no changes
- `crates/wire/` — no changes
- `crates/server/`, `crates/daemon/`, `crates/cli/`, `crates/web/` — no changes
- `migrations/` — no new migrations

### Review Findings

_Code review 2026-07-01 — 3-layer adversarial review (Blind Hunter, Edge Case Hunter, Acceptance Auditor). All layers completed; no layer failures. Edge Case Hunter confirmed key findings via live probe tests against `SharedRenderer`._

#### Decision needed — all resolved (fixed 2026-07-01)

- [x] [Review][Decision] **Epistemic-badge forgery via `class`/`data-*` allowlist** → FIXED: removed the generic `data-` prefix (only `data-trusted-block` is allowlisted) so user `data-epistemic-tier` is stripped by ammonia; added `scrub_user_badge_markup` to drop `epistemic-badge`/`epistemic-tier--*` class tokens from sanitized user content. Test `user_cannot_forge_epistemic_badge`.
- [x] [Review][Decision] **Forgeable `data-trusted-block` sentinel** → FIXED: sentinels now carry a per-render random nonce (`fresh_nonce`, OS-seeded via `RandomState`) in their value, so a user cannot guess a matching marker. Test `sentinel_forgery_cannot_duplicate_trusted_block`.
- [x] [Review][Decision] **Syntect/MathML trusted blocks bypass ammonia** → FIXED: split into a strict `user_sanitizer` and a permissive `trusted_sanitizer`; every trusted block (syntect/MathML/merman SVG/placeholder) now passes through the trusted sanitizer (defense-in-depth). `mstyle` added to the MathML allowlist.
- [x] [Review][Decision] **SVG `style` allowlisted** → FIXED: `style` removed from the SVG attribute allowlist; the trusted sanitizer still allows `style` only on `<span>`/`<pre>` (syntect highlighting). Test `trusted_svg_style_is_stripped`.
- [x] [Review][Decision] **`HeadlessRenderer::new()` not panic-guarded** → FIXED: constructor wrapped in `catch_unwind`; on panic `mermaid` becomes `None` and diagrams degrade to code-block placeholders (no process crash).
- [x] [Review][Decision] **Inline-math misparses currency/escapes** → FIXED: heuristics now require non-space after `$` and before the closing `$`, reject space-only content, honor `\$` escapes, and emit a lone delimiter + keep scanning on no-match (so later valid math isn't swallowed). Tests `currency_not_misparsed_as_math` + `escaped_dollar_is_literal`.

#### Patch — all applied

- [x] [Review][Patch] Inline-math `<span>` sentinel now uses `Event::InlineHtml` (was block-level `Event::Html`) [`crates/adapters/src/render.rs`]
- [x] [Review][Patch] Ammonia `Builder`s cached as fields (`user_sanitizer` + `trusted_sanitizer`), built once in `new()` [`crates/adapters/src/render.rs`]
- [x] [Review][Patch] `math_failure_degrades_to_placeholder` now asserts the placeholder markup (`render-error`) is in `output.html` and no `<script>` survives [`crates/adapters/tests/render.rs`]

#### Deferred

- [x] [Review][Defer] `AssertUnwindSafe` around merman may be unsound if a caught panic leaves the cached `HeadlessRenderer` broken for later reuse — speculative; catch_unwind already prevents the process crash (spec intent); needs merman internals — deferred [`crates/adapters/src/render.rs:152-154`]
- [x] [Review][Defer] Inline math can't span multiple pulldown-cmark `Text` events (`$*x*$` → literal output) — degradation, not unsafe; fix needs cross-event accumulation/pre-scan (rearchitecture) — deferred [`crates/adapters/src/render.rs:398-400`]
- [x] [Review][Defer] `RenderError::MissingEpistemicTier` is unreachable — structurally prevented by `AiDerived { tier }`; dead variant + slightly misleading doc; correct by construction — deferred [`crates/application/src/ports/render.rs:57-64`]
- [x] [Review][Defer] `mstyle` MathML element missing from sanitizer allowlist — contingent on the syntect/MathML sanitization decision above; moot while MathML bypasses ammonia — deferred [`crates/adapters/src/render.rs:61-66`]
- [x] [Review][Defer] Port-level provenance tests (`content_provenance_human_has_no_tier`, `content_provenance_ai_requires_tier`) are vacuous shape tests that restate the enum — low-value, not wrong — deferred [`crates/application/tests/render_port.rs:84-108`]
- [x] [Review][Defer] syntect output shape parsing is fragile (string `find('>')`/`strip_suffix("</pre>")`) + an `expect` panic path — current syntect produces the expected shape (examined, no concrete failure); harden if syntect changes — deferred [`crates/adapters/src/render.rs:218,226-234`]
- [x] [Review][Defer] Unnecessary `source.to_string()` copy per mermaid block in `render_mermaid` — minor per-call allocation — deferred [`crates/adapters/src/render.rs:149`]
- [x] [Review][Defer] Two-pole test is gated by file-level `#![cfg(feature = "render")]` so it is not truly "default-on" (Disaster-flag #9) — the scanner discovers the name (ignores inner attrs) so the gate stays green, but the test only compiles under `--features render`; unavoidable for an adapter-backed two-pole test — deferred [`crates/adapters/tests/sanitizer_two_pole.rs:11`]

_Dismissed (2): two-pole mutant correctly omits only sanitization (matches spec wording, proves the anti-vacuous property — not required to duplicate code/math/highlight); `rm_tags`/`add_clean_content_tags` calls are redundant with ammonia defaults but harmless (explicit defense-in-depth)._
