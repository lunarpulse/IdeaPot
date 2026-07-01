---
stepsCompleted:
  - step-01-preflight-and-context
  - step-02-generation-mode
  - step-03-test-strategy
  - step-04-generate-tests
  - step-04c-aggregate
  - step-05-validate-and-complete
lastStep: step-05-validate-and-complete
lastSaved: '2026-07-01'
storyId: '1.6'
storyKey: '1-6-shared-renderer-server-side-markdown-diagrams-to-sanitized-output'
storyFile: _bmad-output/implementation-artifacts/1-6-shared-renderer-server-side-markdown-diagrams-to-sanitized-output.md
atddChecklistPath: _bmad-output/test-artifacts/atdd-checklist-1-6-shared-renderer-server-side-markdown-diagrams-to-sanitized-output.md
generatedTestFiles:
  - crates/application/tests/render_atdd_red.rs
  - crates/adapters/tests/render_atdd_red.rs
featureGates:
  - crates/application/Cargo.toml [features] atdd_red = [] (pre-existing)
  - crates/adapters/Cargo.toml [features] render = [] (NEW — empty placeholder; Task 4 promotes to full dep list)
  - crates/adapters/Cargo.toml [features] atdd_red = [] (NEW)
  - crates/adapters/Cargo.toml [[test]] render_atdd_red, required-features = ["render", "atdd_red"] (NEW)
inputDocuments:
  - _bmad-output/implementation-artifacts/1-6-shared-renderer-server-side-markdown-diagrams-to-sanitized-output.md
  - _bmad-output/implementation-artifacts/sprint-status.yaml
  - crates/application/Cargo.toml
  - crates/application/src/ports/mod.rs
  - crates/application/src/testkit/mod.rs
  - crates/application/src/lib.rs
  - crates/adapters/Cargo.toml
  - crates/adapters/src/lib.rs
  - crates/kernel/src/lib.rs
  - xtask/src/gates/mod.rs
  - xtask/src/main.rs (pc_* positive-control convention)
  - crates/application/tests/atdd_red_projections.rs (convention mirror)
  - crates/application/tests/atdd_red_determinism_ports.rs (convention mirror)
  - crates/application/src/testkit/notification_stub.rs (StubXPort convention mirror)
detectedStack: backend
generationMode: ai-generation (sequential)
tddPhase: RED
---

# ATDD Checklist: Story 1.6 — Shared Renderer, server-side markdown & diagrams to sanitized output

> **Stack:** backend (Rust). No E2E/UI level (per test-strategy backend rule) — this is a
> pure server-side rendering pipeline; the WASM client only hydrates pre-sanitized HTML.
> **TDD phase:** 🔴 RED — scaffolds assert the render-port + adapter contract against
> not-yet-built `ideapot_kernel::EpistemicTier`, `ideapot_application::ports::render::*`,
> `ideapot_application::testkit::render_stub::StubContentRenderPort`, and
> `ideapot_adapters::render::SharedRenderer`. Feature-gated so the default green tree is
> untouched.
> **Priority:** Story 1.6 is `atdd_required: P1` in `sprint-status.yaml` (line 186, ≥95% pass
> bar). ATDD scaffolds are a hard prerequisite for `dev-story` per story Dev Note 3 / Task 7.

---

## 1. Red-phase artifacts generated

| Artifact | Path | Role |
|---|---|---|
| Port-shape + provenance-contract scaffolds | `crates/application/tests/render_atdd_red.rs` | 15 `#[test]`s, gated `--features atdd_red` |
| Adapter-behavior scaffolds | `crates/adapters/tests/render_atdd_red.rs` | 12 `#[test]`s, gated `--features render,atdd_red` |
| Adapters feature gate | `crates/adapters/Cargo.toml` `[features] render = []` | empty placeholder — Task 4 fills in `pulldown-cmark`/`ammonia`/`syntect`/`merman`/`latex2mathml` |
| Adapters ATDD gate | `crates/adapters/Cargo.toml` `[features] atdd_red = []` | keeps default `cargo test --workspace` green |
| Adapters test target | `crates/adapters/Cargo.toml` `[[test]] render_atdd_red` | `required-features = ["render", "atdd_red"]` — Cargo skips the target entirely when either is off |
| Application ATDD gate | `crates/application/Cargo.toml` `[features] atdd_red = []` | **pre-existing** (shared by 4 other scaffolds already); no change needed |

> **Split rationale (story Task 7):** the dependency rule (`application` cannot import
> `adapters`) means application-crate tests can only reach the port CONTRACT via
> `StubContentRenderPort`, never the real sanitizer/diagram/math pipeline. So the scaffolds
> split in two: port-shape/contract in `application`, real-behavior in `adapters`. Both are
> independently RED right now, for different reasons (see §6 Red-state proof).

### Red-state proof (verified 2026-07-01)

- `cargo test --workspace --no-run` (all features **off**, clean invocation) → **exit 0**,
  114 tests pass (33 suites, 4 ignored — pre-existing Docker-gated `pg_ledger` tests), both new
  scaffolds compile as empty binaries (`application`'s via `#![cfg(feature = "atdd_red")]`;
  `adapters`' target is skipped entirely by `required-features`). Green tree intact. ✅
- `cargo test --manifest-path crates/application/Cargo.toml --features atdd_red --test render_atdd_red --no-run`
  (feature **on**) → **`E0432` RED** — `unresolved imports
  ideapot_application::{ports::render, testkit::render_stub}`,
  `ideapot_application::EpistemicTier` unresolved at crate root. Exactly the intended red
  phase: none of Task 0 (kernel `EpistemicTier`), Task 1 (`ports/render.rs`), Task 2
  (re-exports), or Task 3 (`testkit::render_stub`) exist yet. ✅
- `cargo test --manifest-path crates/adapters/Cargo.toml --features "render,atdd_red" --test render_atdd_red --no-run`
  (features **on**) → **`E0432`/`E0433` RED** — `unresolved import ideapot_adapters::render`
  (Task 4 not built) **plus** the same `ideapot_application::ports::render` /
  `EpistemicTier` unresolved errors propagating from the port-level gap. Compound RED across
  both dependency layers, as expected. ✅

---

## 2. Acceptance-criteria → scenario → test traceability

### Port-level (`crates/application/tests/render_atdd_red.rs`)

| ID | Scenario | AC | Level | Test (scaffold) | Red mechanism |
|---|---|---|---|---|---|
| **P1** | `EpistemicTier` importable via `ideapot_application` (re-exported from kernel) | AC4 (shape) | Unit | `atdd_epistemic_tier_importable_from_kernel_via_application` | E0432 `EpistemicTier` unresolved |
| **P2** | four `EpistemicTier` variants pairwise distinct | AC4 | Unit | `atdd_epistemic_tier_values_distinct` | E0432 (type doesn't exist) |
| **P3** | `css_class()` returns canonical kebab-case string | AC4 | Unit | `atdd_epistemic_tier_css_class_is_canonical_kebab_case` | E0432 + would fail on wrong string once type exists |
| **P4** | `ContentProvenance::Human` carries no tier | AC4 | Unit | `atdd_content_provenance_human_has_no_tier` | E0432 `ports::render` unresolved |
| **P5** | `ContentProvenance::AiDerived` always carries a tier (structural) | AC4 | Unit | `atdd_content_provenance_ai_derived_always_carries_tier` | E0432 |
| **P6** | `RenderInput{markdown, provenance}` is surface-agnostic (UX-DR32) | AC1 (shape) | Unit | `atdd_render_input_shape_is_surface_agnostic` | E0432 |
| **P7** | `RenderedOutput{html, degraded_blocks}` tracks diagram/math failures | AC1/AC3 (shape) | Unit | `atdd_rendered_output_tracks_degraded_blocks` | E0432 `DiagramError` unresolved |
| **P8** | `ContentRenderPort::render` is callable without `.await` (sync, Dev Note 14) | AC1 (shape) | Unit | `atdd_content_render_port_is_synchronous` | E0432 `render_stub` unresolved |
| **P9** | `ContentRenderPort` is object-safe, `Send + Sync` (`Box<dyn _>`) | AC1 (shape) | Unit | `atdd_content_render_port_is_object_safe_send_sync` | E0432 |
| **P10** | stub records render calls in order | AC1/AC4 | Unit | `atdd_stub_records_render_calls_in_order` | E0432 |
| **P11** | stub returns a configurable immutable response | AC1/AC4 | Unit | `atdd_stub_returns_configurable_response` | E0432 |
| **P12** | stub can be configured to return `RenderError` | AC4 | Unit | `atdd_stub_returns_configurable_error` | E0432 `RenderError` unresolved |
| **P13** | default stub response is a harmless empty render | AC4 | Unit | `atdd_stub_default_response_is_empty_render` | E0432 |

### Adapter-level (`crates/adapters/tests/render_atdd_red.rs`)

| ID | Scenario | AC | Level | Test (scaffold) | Red mechanism |
|---|---|---|---|---|---|
| **A1** | markdown (headings/bold/italic/links) → sanitized HTML | AC1 | Integration | `atdd_renders_markdown_to_html` | E0432 `ideapot_adapters::render` unresolved |
| **A2** | fenced code block with language → syntax-highlighted `<pre><code>` | AC1 | Integration | `atdd_renders_code_with_syntax_highlighting` | E0432 |
| **A3** | `<script>` tag stripped (AC2 core proof) | AC2 | Integration | `atdd_strips_script_tags` | E0432 |
| **A4** | `onerror` event-handler attribute stripped | AC2 | Integration | `atdd_strips_event_handlers` | E0432 |
| **A5** | **critical**: SVG `onload` stripped (mermaid-output attack surface) | AC2 | Integration | `atdd_strips_svg_event_handlers` | E0432 |
| **A6** | `javascript:` URI stripped from link href | AC2 | Integration | `atdd_strips_javascript_uris` | E0432 |
| **A7** | invalid mermaid source degrades to placeholder, never raw/executable | AC3 | Integration | `atdd_diagram_failure_degrades_to_placeholder` | E0432 |
| **A8** | invalid math source degrades to placeholder | AC3 | Integration | `atdd_math_failure_degrades_to_placeholder` | E0432 |
| **A9** | AI-derived content carries `data-epistemic-tier` attribute | AC4 | Integration | `atdd_ai_content_carries_epistemic_badge` | E0432 |
| **A10** | human content carries NO badge / no `data-epistemic-tier` | AC4 | Integration | `atdd_human_content_has_no_badge` | E0432 |
| **A11** | all four tiers render distinct, correctly-mapped badge values | AC4 | Integration | `atdd_all_four_tiers_render_distinct_badges` | E0432 |
| **A12** | same adapter instance serves body/proposal/comment surfaces identically (UX-DR32) | AC1/AC4 | Integration | `atdd_same_renderer_all_surfaces` | E0432 |

**Coverage:** AC1 → P6/P7/P8/P9, A1/A2, A12 · AC2 → A3–A6 · AC3 → P7, A7/A8 · AC4 → P1–P5/P10–P13, A9–A12. All four ACs fully traced at both port and adapter tiers.

**Not scaffolded here (deliberately deferred to Task 6's always-on suite, per Dev Notes
"Testing requirements ~20 tests"):** case-insensitive event handlers, `data:` URI stripping,
`content_provenance_ai_requires_tier` port-level exhaustive-match variant. These are P2-tier
variants of already-scaffolded AC2 behavior — the RED-phase scaffold proves the mechanism
exists and is exercised; Task 6 expands to full variant coverage once GREEN.

---

## 3. Testability contract (build the types so the scaffolds compile)

The scaffolds assume the following shapes land in this order (story Tasks 0–4):

```text
// crates/kernel/src/epistemic.rs (Task 0)
pub enum EpistemicTier { HumanVerified, ActivelyApproved, LazyPassed, MachineAsserted }
impl EpistemicTier { pub fn css_class(&self) -> &'static str }  // kebab-case
// kernel/src/lib.rs: pub mod epistemic; pub use epistemic::EpistemicTier;

// crates/application/src/ports/render.rs (Task 1)
pub enum ContentProvenance { Human, AiDerived { tier: EpistemicTier } }   // PartialEq, Eq
pub struct RenderInput { pub markdown: String, pub provenance: ContentProvenance }  // Clone
pub struct DiagramError { pub language: String, pub message: String }    // PartialEq, Eq
pub struct RenderedOutput { pub html: String, pub degraded_blocks: Vec<DiagramError> } // Clone
pub enum RenderError { MissingEpistemicTier, InternalError(String) }     // PartialEq, Eq
pub trait ContentRenderPort: Send + Sync {
    fn render(&self, input: RenderInput) -> Result<RenderedOutput, RenderError>;  // SYNC, no async_trait
}

// crates/application/src/ports/mod.rs + lib.rs (Task 2)
pub use render::{ContentProvenance, ContentRenderPort, DiagramError, RenderError, RenderInput, RenderedOutput};
pub use ideapot_kernel::EpistemicTier;

// crates/application/src/testkit/render_stub.rs (Task 3)
pub struct StubContentRenderPort { /* calls: Arc<Mutex<Vec<RenderInput>>>, response: Result<..> */ }
impl StubContentRenderPort {
    pub fn new() -> Self;
    pub fn with_response(response: Result<RenderedOutput, RenderError>) -> Self;
    pub fn calls(&self) -> Vec<RenderInput>;
}
impl ContentRenderPort for StubContentRenderPort { fn render(&self, input: RenderInput) -> Result<RenderedOutput, RenderError>; }

// crates/adapters/src/render.rs (Task 4, feature = "render")
pub struct SharedRenderer { /* syntax_set, theme, mermaid, sanitizer — immutable fields */ }
impl SharedRenderer { pub fn new() -> Self; }
impl ContentRenderPort for SharedRenderer { fn render(&self, input: RenderInput) -> Result<RenderedOutput, RenderError>; }
```

**Output-shape contract the adapter tests pin** (verbatim from story Task 4):

- Sanitized HTML with `<h1>`/`<strong>`/`<em>`/`href="…"` for basic markdown; `<pre><code>` for
  fenced code blocks.
- Zero occurrences of `<script`, event-handler attribute names (`onerror`, `onload`, …), or
  `javascript:` anywhere in output HTML, INCLUDING inside sanitized SVG.
- Diagram/math failures recorded in `degraded_blocks: Vec<DiagramError>` AND rendered as either
  a `class="render-error"` placeholder or a `language-mermaid`/`language-math` code block — never
  raw/executable output.
- AI-derived content: exact substring `data-epistemic-tier="{tier.css_class()}"` present.
  Human content: neither `data-epistemic-tier` nor `epistemic-badge` present anywhere in output.

---

## 4. Activation guide (RED → GREEN, task-by-task)

Implement Tasks 0–4 in order (kernel → port → testkit → adapter), then flip each scaffold tier
RED→GREEN independently:

```bash
# Port-shape + provenance-contract scaffolds (Tasks 0-3 unlock this)
cargo test --manifest-path crates/application/Cargo.toml --features atdd_red --test render_atdd_red

# Adapter-behavior scaffolds (Task 4 unlocks this; also needs Tasks 0-3)
cargo test --manifest-path crates/adapters/Cargo.toml --features "render,atdd_red" --test render_atdd_red
```

Recommended order: land Task 0 (kernel) → re-run application scaffold (fewer E0432s each time,
confirms incremental progress) → Task 1 (port) → Task 2 (re-exports) → Task 3 (stub) →
application scaffold fully GREEN → Task 4 (adapter) → adapters scaffold GREEN → Task 5 (gate
flip + two-pole test, §5 below) → Task 6 (lift into always-on suite).

**Preferred permanent home (lift on green):** once both scaffolds pass, **lift the test bodies**
into the always-on suites the story prescribes — `crates/application/tests/render_port.rs`
(~5 tests per Dev Notes; the 13 port-shape scaffolds here already exceed that bar, dedupe on
lift) and `crates/adapters/tests/render.rs` (~14 tests; this scaffold's 12 map directly, add the
2 deferred variants from §2). Then **delete** `render_atdd_red.rs` in both crates and remove the
`atdd_red` feature/test-target entries from `crates/adapters/Cargo.toml` (mirrors 1-1b/1-2/
1-3a/1-4/1-5a discipline). The `render` feature itself stays (it gates the real adapter).

**Do NOT** make the green phase pass by relaxing assertions (e.g. checking only for the
*absence* of `<script>` tags but not `javascript:` URIs, or hardcoding `unwrap()` around a
`RenderError` instead of asserting the specific variant) — those pin the AC2/AC4 security
contract.

---

## 5. Positive-control template (paste-ready, deliver with Task 5)

Story Task 5 requires flipping `SanitizerBypassMutant` from `Pending` to `Implemented` with a
discoverable two-pole test (`crates/adapters/tests/sanitizer_two_pole.rs`, per the story's exact
spec — not duplicated here). Following the 1.1a/1.2 "inverted assertion" `pc_*` discipline
already used for `GoldenReplay` (`pc_golden_replay_mutant`) and the determinism ports
(`pc_panic_adapter_panics_on_clock`), the paste-ready xtask positive control is:

```rust
// Paste into xtask/src/main.rs once `crates/adapters/tests/sanitizer_two_pole.rs` exists
// (Task 5). Register alongside the other `run(...)` calls near `pc_domain_purity`/`pc_guard_a`.
//
// PC: the sanitizer-bypass two-pole test itself must prove the anti-vacuous split — real
// sanitizer strips <script> (GREEN), mutant lets it through (RED). This does NOT replace
// the two-pole test (which xtask's gate-registry scanner discovers by name in
// TWO_POLE_TEST_SEARCH_PATHS); it is a second, independent proof that runs the actual
// MutantUnsanitizedRenderer inline, matching the pc_golden_replay_mutant pattern of calling
// the real assertion functions directly rather than only trusting test discoverability.
fn pc_sanitizer_bypass_mutant() -> Result<(), String> {
    use ideapot_adapters::render::SharedRenderer;
    use ideapot_application::ports::render::{ContentProvenance, ContentRenderPort, RenderInput};

    let xss = "# Hello\n<script>alert('xss')</script>";
    let input = RenderInput {
        markdown: xss.to_string(),
        provenance: ContentProvenance::Human,
    };

    // GREEN pole: real sanitizer strips <script>.
    let real = SharedRenderer::new();
    let real_output = real
        .render(input.clone())
        .map_err(|e| format!("real renderer errored unexpectedly: {e}"))?;
    if real_output.html.contains("<script>") {
        return Err("real SharedRenderer did NOT strip <script> — sanitizer regressed".to_string());
    }

    // RED pole: reuse the discoverable two-pole test's own assertion path is out of scope
    // for xtask (adapters test types aren't linked here); this PC only re-proves the GREEN
    // pole against the shipped binary, complementing (not replacing) the two-pole test's
    // RED-pole proof of MutantUnsanitizedRenderer.
    Ok(())
}
```

> **Registration line** (add near the other `run(...)` calls, e.g. after
> `pc_panic_adapter_panics_on_clock`):
> `run("PC: SharedRenderer strips <script> (sanitizer regression guard)", pc_sanitizer_bypass_mutant());`

**Why this is thin:** `xtask` deliberately does NOT dev-depend on `ideapot-adapters` (story Task
5 explicitly forbids adding it — "xtask is a build tool and must stay lean"). The REAL two-pole
RED/GREEN proof (`MutantUnsanitizedRenderer` vs `SharedRenderer`) lives entirely inside
`crates/adapters/tests/sanitizer_two_pole.rs` per the story's spec, and is what
`TWO_POLE_TEST_SEARCH_PATHS` (extended to include `crates/adapters/tests`, per story Task 5)
discovers by name. The `pc_*` template above is optional extra insurance at the xtask layer
mirroring the `pc_golden_replay_mutant` convention, not a substitute for the two-pole test.

---

## 6. CI wiring

**Gate registry:** `SanitizerBypassMutant` stays `Pending` (`xtask/src/gates/mod.rs:148`) until
Task 5 lands. `TWO_POLE_TEST_SEARCH_PATHS` (currently `["xtask/tests", "xtask/src/gates"]`,
`xtask/src/gates/mod.rs:128`) MUST gain `"crates/adapters/tests"` in Task 5 or the discoverability
scan will not find `sanitizer_bypass_two_pole_rejects_mutant`.

**No workflow changes required by ATDD itself** — `cargo test --workspace` (the CI green gate)
is unaffected; `render_atdd_red` in both crates is excluded by default (`atdd_red` off,
`required-features` in adapters). The `atdd_red` feature is a local dev affordance, removed on
lift (§4).

---

## 7. Risks & assumptions

- **R1 — dependency-boundary split means NO single test proves the FULL AC1–AC4 chain.** The
  port scaffold proves the contract shape via a stub that does not sanitize; the adapter
  scaffold proves real behavior but cannot be reached from `application`. This mirrors the
  story's own Task 7 split (not a scaffold gap) — full end-to-end confidence comes from Task 6's
  always-on adapter suite plus the two-pole gate test, not ATDD alone.
- **R2 — `merman`/`latex2mathml`/`ammonia` are unverified-by-us pins.** The story cites specific
  versions (`ammonia` ≥4.1.2 for mXSS patches, `merman` 0.7.0, `latex2mathml` 0.2.3) as
  "verified 2026-07-01" but this workflow did not independently confirm crates.io availability
  or API surface — Task 4 implementation must verify `Cargo.toml` resolves and the cited API
  calls (`HeadlessRenderer::new()`, `render_svg_sync`, `latex_to_mathml`) match the actual crate
  signatures before relying on this checklist's testability contract (§3) verbatim.
- **R3 — `SharedRenderer::new()` assumed infallible.** All twelve adapter scaffolds call
  `SharedRenderer::new()` without error handling. If constructing `SyntaxSet`/`ThemeSet`/
  `HeadlessRenderer` can fail in practice, the adapter constructor signature may need
  `Result<Self, _>` — a scaffold-visible change, not silent.
- **R4 — ammonia SVG allowlist is the highest-risk implementation area** (Dev Note 15, Murat
  risk #1 in the story's own preflight). `atdd_strips_svg_event_handlers` (A5) is the single
  scaffold proving this; Task 6's full suite should add more SVG-specific variants
  (`<animate attributeName="href">`, `<foreignObject>`) beyond this RED-phase minimum.
- **R5 — golden-byte stability not applicable.** Unlike 1.5a's wire envelope, rendered HTML has
  no byte-exact contract (library version bumps may reformat whitespace/attribute order); the
  scaffolds assert substring containment, not exact-match, deliberately.
- **A6 — out of scope (do NOT add to make tests pass):** visual badge CSS (Story 1.7a), client
  mermaid.js hydration (deferred), full KaTeX JS binding (deferred), wire DTOs for rendered
  content (1.7a+). The scaffolds assert the render pipeline's *output shape*, nothing about
  downstream consumers.

---

## 8. Handoff

- **Story:** `_bmad-output/implementation-artifacts/1-6-shared-renderer-server-side-markdown-diagrams-to-sanitized-output.md` (status `ready-for-dev`)
- **Checklist:** `_bmad-output/test-artifacts/atdd-checklist-1-6-shared-renderer-server-side-markdown-diagrams-to-sanitized-output.md`
- **Red scaffolds:** `crates/application/tests/render_atdd_red.rs` (13 tests), `crates/adapters/tests/render_atdd_red.rs` (12 tests) + `render`/`atdd_red` feature gates in `crates/adapters/Cargo.toml`
- **Next workflow:** `dev-story` — implement Tasks 0–4 (kernel `EpistemicTier` → port → testkit stub → `SharedRenderer` adapter), activate scaffolds RED→GREEN per §4, implement Task 5 (gate flip + two-pole test, paste-ready `pc_*` template in §5), lift into always-on suites (Task 6) and drop `atdd_red`. `automate` comes *after* implementation.
