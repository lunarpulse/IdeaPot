---
title: "Sprint Change Proposal — Leptos-to-Dioxus UI Framework Migration"
date: 2026-07-01
author: Lunarpulse (via bmad-correct-course)
status: proposed
change_type: substitutive (web framework swap; no new D-number; no story renumber)
scope_classification: Moderate (two crates rewritten, build tooling replaced, docs updated; domain/application/kernel/wire untouched)
sources_of_truth:
  - https://dioxuslabs.com/learn/0.7/ (Dioxus 0.7 stable documentation)
  - https://docs.rs/dioxus/0.7.9 (latest stable: 0.7.9, 2026-05-08)
  - https://crates.io/crates/dioxus (crate registry)
supporting_inputs:
  - _bmad-output/planning-artifacts/architecture.md
  - _bmad-output/planning-artifacts/epics.md
  - _bmad-output/implementation-artifacts/sprint-status.yaml
  - crates/web/ (current Leptos UI — 785 lines, 11 files)
  - crates/server/src/main.rs (current Leptos SSR composition root — 33 lines)
artifacts_modified:
  - _bmad-output/planning-artifacts/architecture.md
  - _bmad-output/planning-artifacts/epics.md
  - CONVENTIONS.md
  - Cargo.toml (workspace)
  - crates/web/ (full rewrite)
  - crates/server/ (full rewrite)
  - style/tailwind.css (one line)
  - xtask/src/gates/mod.rs (gate reference update)
---

# Sprint Change Proposal — Leptos-to-Dioxus UI Framework Migration

## Section 1 — Issue Summary

**Trigger (proactive, not a defect).** The user requests migrating the web UI framework from Leptos 0.8 to Dioxus 0.7 (latest stable: 0.7.9) to leverage Dioxus's innovative features — unified multi-platform target (web/desktop/mobile from one codebase), built-in Axum integration, simplified dependency tree, Rust-native control flow in templates, and the `dx` CLI's hot-reload/asset pipeline.

**Why now.** Story 1.7a (design tokens, 3-view shell, command palette skeleton, a11y gate) just shipped the first UI skeleton. The entire Leptos surface is ~785 lines across 11 files — 7 components, most of them stubs. Every subsequent story adds more framework-specific code. **This is the cheapest moment to migrate; cost increases monotonically from here.**

**Structural safety.** The hexagonal architecture (D31) was explicitly designed to isolate the UI framework. A framework swap touches **only two crates** (`web/`, `server/`) and build tooling. The domain, kernel, wire, application, adapters, daemon, and cli crates are **completely untouched** — zero lines change in the determinism spine.

---

## Section 2 — Impact Analysis

### 2.1 Scope Boundary (what changes vs. what doesn't)

| Layer | Impact | Lines affected |
|---|---|---|
| `crates/web/` | **Full rewrite** — all 11 `.rs` files (785 lines) | ~785 → ~700 (Dioxus RSX is more concise) |
| `crates/server/src/main.rs` | **Full rewrite** — SSR composition root (33 lines) | ~33 → ~25 |
| Workspace `Cargo.toml` | Dependency swap + remove `[[workspace.metadata.leptos]]` | ~30 lines edited |
| `crates/web/Cargo.toml` | Dependency swap (leptos→dioxus) | ~15 lines edited |
| `crates/server/Cargo.toml` | Dependency swap (leptos/leptos_axum→dioxus) | ~10 lines edited |
| `style/tailwind.css` | `@source` directive stays same path; verify Dioxus RSX class scanning | 1 line potential edit |
| `Dioxus.toml` | **New file** — replaces `[[workspace.metadata.leptos]]` | ~25 lines (new) |
| `xtask/src/gates/mod.rs` | Gate description text update (Leptos→Dioxus) if any | Minor |
| `CONVENTIONS.md` | One line: "Leptos context" → "Dioxus context" | 1 line |
| **architecture.md** | All "Leptos" references → "Dioxus"; SSR/hydration patterns updated | ~40 occurrences |
| **epics.md** | Story 1.7a description + any Leptos references | ~5 occurrences |
| `crates/domain/` | **UNTOUCHED** | 0 |
| `crates/kernel/` | **UNTOUCHED** | 0 |
| `crates/wire/` | **UNTOUCHED** | 0 |
| `crates/application/` | **UNTOUCHED** | 0 |
| `crates/adapters/` | **UNTOUCHED** | 0 |
| `crates/daemon/` | **UNTOUCHED** | 0 |
| `crates/cli/` | **UNTOUCHED** | 0 |

### 2.2 Epic Impact

| Epic | Impact | Reorder? |
|---|---|---|
| **Epic 1** (Foundation) | Story 1.7a artifact updated to reference Dioxus; 1.7b+ stories build on Dioxus instead of Leptos. No scope change. | No |
| **Epics 2–11** | Untouched. Future stories referencing UI components will use Dioxus patterns. | No |

**Dependency flow is preserved (forward-only E1 → … → E11).** No story is added, removed, or renumbered. The migration is a **substitution within Story 1.7a's scope** (the UI skeleton), not a new story.

### 2.3 Artifact Conflicts

- **architecture.md** — "Leptos" → "Dioxus" in: Starter Template Evaluation (§), Project Structure (§), Architectural Boundaries (§), Pattern 5 (wire DTOs), Pattern 8 (frontend consistency), Requirements→Structure Mapping. **No D-number changes.** The decisions (D5/D25/D26/D35/D45/D46) are framework-agnostic and their substance is unchanged.
- **epics.md** — story descriptions that mention "Leptos" updated to "Dioxus".
- **CONVENTIONS.md** — one line: "Register via `CommandRegistry` (Leptos context)" → "Register via `CommandRegistry` (Dioxus context)".
- **PRD** — **no conflict.** The PRD names no UI framework.
- **UX** — **no impact.** DESIGN.md and EXPERIENCE.md are framework-agnostic.

### 2.4 Technical Impact (invariants — explicitly affirmed)

- **Determinism substrate (D1/D3/D11/D13/D29) — UNTOUCHED.** The domain, kernel, canonical codec, hash chain, golden vectors, and replay infrastructure have zero dependency on the UI framework.
- **Hexagonal ports (D31) — UNTOUCHED.** Port traits, conformance suites, and adapters are unchanged.
- **SSE transport (D45) — UNCHANGED.** The SSE-down + POST-up transport is custom Axum code. Dioxus fullstack also builds on Axum 0.8 (same version), so custom routes compose identically. The `wire` SSE envelope tagged union is framework-agnostic.
- **Server functions (D25/Pattern 5) — API-COMPATIBLE.** Dioxus 0.7 supports `#[server]` / `#[post]` / `#[get]` server functions that compile to Axum endpoints. The wire DTO discipline (Pattern 5: `XxxWire` DTOs, domain types never exposed to the framework) is preserved — Dioxus server functions transport `XxxWire` exactly as Leptos server functions would.
- **WASM boundary (Pattern 5) — PRESERVED.** Dioxus uses Cargo features (`web` for WASM, `server` for SSR) for the same wasm/native split. The adapters crate stays out of the WASM dependency tree. `kernel`/`wire` remain wasm-clean.
- **Tailwind CSS — COMPATIBLE.** Dioxus 0.7 auto-detects `tailwind.css` at the project root and starts the Tailwind CLI watcher. RSX class attributes (`class: "flex h-screen..."`) are string-valued, so Tailwind's content scanner picks them up. The `@source` directive in `style/tailwind.css` scans `../crates/web/src/**/*.rs` — this path is unchanged.
- **a11y SSR tests — ADAPTED.** The `a11y_shell_keyflow_tests.rs` tests render the shell to HTML and assert ARIA landmarks/dialog/live-region. Dioxus SSR (`dioxus_ssr::render_element(...)` or `dioxus::ssr::render(...)`) produces equivalent HTML. The assertions against HTML string content are framework-agnostic.

---

## Section 3 — Dioxus 0.7 API Mapping (concrete translation reference)

### 3.1 Dependency Mapping

| Leptos (current) | Dioxus 0.7 (target) |
|---|---|
| `leptos = "0.8"` | `dioxus = { version = "0.7", features = ["fullstack", "router"] }` |
| `leptos_router = "0.8"` | included in `dioxus` |
| `leptos_meta = "0.8"` | included in `dioxus` (`document::*`) |
| `leptos_axum = "0.8"` | included in `dioxus` (`dioxus::server::*`) |
| `cargo-leptos` (build tool) | `dx` CLI (`dx serve`, `dx build`) |
| `[[workspace.metadata.leptos]]` | `Dioxus.toml` (project root) |

### 3.2 Component Syntax Mapping

| Leptos | Dioxus 0.7 |
|---|---|
| `#[component] fn Foo() -> impl IntoView` | `#[component] fn Foo() -> Element` |
| `view! { <div class="x">...</div> }` | `rsx! { div { class: "x", ... } }` |
| `RwSignal::new(val)` | `use_signal(\|\| val)` |
| `signal.get()` | `signal()` or `signal.read()` |
| `signal.set(v)` | `signal.set(v)` |
| `signal.update(\|v\| *v = ...)` | `*signal.write() = ...` |
| `provide_context(val)` | `use_context_provider(\|\| val)` |
| `use_context::<T>()` | `use_context::<T>()` |
| `Callback::new(move \|_\| ...)` | plain closures / `EventHandler` |
| `<Show when=move \|\| cond>` | `if cond { rsx!(...) }` |
| `<For each=iter key=\|x\| x.id let:x>` | `for x in iter { rsx!(...) }` |
| `on:click=move \|_\| ...` | `onclick: move \|_\| ...` |
| `leptos::web_sys` | `web_sys` (direct, or `dioxus::prelude::document()`) |
| `.to_html()` (SSR render) | `dioxus::ssr::render(...)` |
| `<Router><Routes>` (component-based) | `Router::<Route> {}` (enum-based, type-safe) |
| `<Route path=StaticSegment("") view=Foo/>` | `#[derive(Routable)] enum Route { #[route("/")] Home }` |
| `<Stylesheet href="..."/>` | `document::Stylesheet { href: asset!("...") }` |
| `<Title text="..."/>` | `document::Title { "..." }` |

### 3.3 Server/SSR Pattern

**Current (Leptos):**
```rust
#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() {
    let conf = get_configuration(None).expect("leptos configuration");
    let routes = generate_route_list(App);
    let app = Router::new()
        .leptos_routes(&leptos_options, routes, || shell(leptos_options.clone()))
        .fallback(leptos_axum::file_and_error_handler(shell))
        .with_state(leptos_options);
    axum::serve(listener, app.into_make_service()).await;
}
```

**Target (Dioxus 0.7):**
```rust
fn main() {
    #[cfg(feature = "server")]
    dioxus::serve(|| async move {
        let router = dioxus::server::router(App);
        // custom Axum routes for SSE, POST commands, etc. compose here
        Ok(router)
    });

    #[cfg(not(feature = "server"))]
    dioxus::launch(App);
}
```

### 3.4 Router Pattern

**Current (Leptos — component-based):**
```rust
Router > Routes > Route path=StaticSegment("") view=WorkspaceShell
```

**Target (Dioxus 0.7 — enum-based, type-safe):**
```rust
#[derive(Clone, Debug, PartialEq, Routable)]
enum Route {
    #[route("/")]
    WorkspaceShell,
}

fn main() {
    dioxus::launch(|| rsx! { Router::<Route> {} });
}
```

### 3.5 Build Tooling

**Current:** `cargo leptos serve` / `cargo leptos build`
**Target:** `dx serve` / `dx build`

**New file — `Dioxus.toml`:**
```toml
[application]
name = "ideapot"
default_platform = "fullstack"
out_dir = "dist"
asset_dir = "public"

[web.app]
title = "IdeaPot"

[web.watcher]
reload_html = true
watch_path = ["crates/web/src", "crates/server/src", "style"]

[web.resource]
style = ["/tailwind.css"]
script = []

[web.resource.dev]
script = []
```

### 3.6 Feature Flags

**Current:** `hydrate` / `ssr`
**Target:** `web` / `server`

The `web` feature compiles to WASM (client hydration). The `server` feature compiles the SSR binary. Same two-target split, different names.

---

## Section 4 — Detailed Change Proposals

### 4.A Workspace `Cargo.toml`

**A1 — Remove Leptos dependencies.** Delete: `leptos`, `leptos_axum`, `leptos_router`, `leptos_meta` from `[workspace.dependencies]`.

**A2 — Add Dioxus dependency.** Add:
```toml
dioxus = { version = "0.7", default-features = false, features = ["fullstack", "router"] }
```

**A3 — Remove `[[workspace.metadata.leptos]]` section.** The entire `[[workspace.metadata.leptos]]` block (lines 66–82) is replaced by `Dioxus.toml`.

**A4 — Keep `wasm-bindgen`, `console_error_panic_hook`, `web-sys`.** These remain for direct WASM/DOM access (keyboard listeners, theme detection). Dioxus also uses `wasm-bindgen` internally.

### 4.B `crates/web/Cargo.toml`

**B1 — Replace Leptos deps with Dioxus.** Remove `leptos`, `leptos_router`, `leptos_meta`. Add `dioxus = { workspace = true }`.

**B2 — Update feature flags.** `hydrate` → `web` (maps to `dioxus/web`); `ssr` → `server` (maps to `dioxus/server`).

### 4.C `crates/server/Cargo.toml`

**C1 — Replace `leptos`/`leptos_axum` with `dioxus`.** The `dioxus` crate includes the Axum server integration.

**C2 — Update feature flags.** `ssr` → `server`.

### 4.D `crates/web/src/` — Component Rewrite

All 11 files rewritten from Leptos `view!` syntax to Dioxus `rsx!` syntax. The translation is mechanical (see §3.2 mapping). Key files:

- **`lib.rs`** — `hydrate()` entry point → `dioxus::launch(App)` under `#[cfg(feature = "web")]`.
- **`app.rs`** — `shell()` HTML wrapper removed (Dioxus handles this); `App` component uses `Router::<Route> {}` with a `#[derive(Routable)]` enum; `document::Stylesheet` / `document::Title` replace `<Stylesheet>` / `<Title>`.
- **`components/shell.rs`** (321 lines) — largest component. `RwSignal` → `use_signal`; `provide_context` → `use_context_provider`; `view!` → `rsx!`; `<Show>` → `if`; `on:click` → `onclick:`; `#[cfg(feature = "hydrate")]` → `#[cfg(feature = "web")]`. The `web_sys` keyboard/theme setup code ports directly (Dioxus also supports `web_sys` on WASM).
- **`components/command_palette.rs`** (198 lines) — `CommandRegistry` signal pattern translates directly. `Callback` → closures or `EventHandler`. `<For>` → `for`.
- **Stub components** (consensus_rail, convergence_panel, dag_view, document_view, outline_rail — ~19-23 lines each) — trivial `view!` → `rsx!` translation.
- **`a11y_shell_keyflow_tests.rs`** (79 lines) — SSR render call updated; HTML string assertions unchanged.

### 4.E `crates/server/src/main.rs`

Full rewrite to Dioxus `dioxus::serve` / `dioxus::server::router` pattern (see §3.3). Custom Axum routes for SSE/POST (future stories 3.1+) compose identically via `.route()` on the returned router.

### 4.F `Dioxus.toml` (new file)

Created at project root (see §3.5).

### 4.G `style/tailwind.css`

Line 16: `@source "../crates/web/src/**/*.rs";` — keep as-is. Dioxus RSX uses `class: "..."` string attributes which Tailwind's content scanner picks up. Verify with a test build. If needed, Dioxus 0.7 also auto-detects `tailwind.css` at the root.

### 4.H `CONVENTIONS.md`

Line 94: "Register via `CommandRegistry` (Leptos context)" → "Register via `CommandRegistry` (Dioxus context)".

### 4.I Architecture & Planning Docs

**I1 — architecture.md:** Global find-and-replace "Leptos" → "Dioxus" in all narrative text. Update:
- Starter Template Evaluation: Leptos 0.8 → Dioxus 0.7; `cargo-leptos` → `dx`; server functions / SSR / hydration patterns.
- Project Structure: `server/` description "Leptos SSR + Axum" → "Dioxus SSR + Axum"; `web/` description "Leptos WASM" → "Dioxus WASM".
- Architectural Boundaries: "Leptos honesty" paragraph → "Dioxus honesty" with updated feature names.
- Pattern 5: wire DTO paragraph → update framework name.
- Pattern 8: "Leptos `Resource`/`Suspense`" → "Dioxus `Resource`/`Suspense`".
- API boundaries: "Leptos server functions" → "Dioxus server functions".
- Feature flag names: `hydrate`/`ssr` → `web`/`server` throughout.

**Substance unchanged.** D5, D25, D26, D35, D45, D46 decisions are about transport/rendering architecture, not the UI framework. Their text is updated only where it names "Leptos" as an implementation choice.

**I2 — epics.md:** Update Story 1.7a description and any Leptos references in Epic 1 design notes.

**I3 — sprint-status.yaml:** No change (story IDs unchanged; 1.7a stays in `review`).

---

## Section 5 — Trade-off Analysis

### 5.1 Arguments FOR (benefits driving this decision)

1. **Multi-platform target.** Dioxus compiles to web, desktop (native), and mobile from one codebase. If IdeaPot ever needs a desktop app (the daemon already runs locally), this eliminates a separate UI stack.
2. **Simplified dependency tree.** One `dioxus` crate replaces four (`leptos` + `leptos_router` + `leptos_meta` + `leptos_axum`).
3. **Rust-native control flow.** `if/for/match` in RSX instead of `<Show>`/`<For>` components — more idiomatic Rust, better IDE support.
4. **`dx` CLI.** Hot-reload RSX, integrated Tailwind auto-detection, asset pipeline with `asset!()` macro for hashing/optimization.
5. **Axum 0.8 alignment.** Dioxus 0.7 uses Axum 0.8 — same version IdeaPot already pins. Zero version conflict.
6. **Type-safe routing.** `#[derive(Routable)]` enum routing with compile-time checked route parameters vs. Leptos's component-based routing.
7. **Timing.** The UI is ~785 lines of skeleton code. Migration cost only increases from here.

### 5.2 Arguments AGAINST (risks acknowledged)

1. **Sprint disruption.** Story 1.7a is in `review` — this resets the UI crate. Mitigated by: the skeleton is small, and all a11y assertions translate directly.
2. **SSR maturity.** Leptos's SSR + hydration on Axum is battle-tested. Dioxus fullstack SSR is stable (0.7.9, nine patch releases) but younger. Mitigated by: our SSR surface is tiny (one shell render); the real-time transport is custom Axum code independent of the framework.
3. **Ecosystem size.** Leptos has more third-party component libraries. Mitigated by: we're hand-building all components per the architecture decision (no component library — the editorial identity requires it).
4. **`dx` CLI vs `cargo-leptos`.** Different build tool → CI/CD pipeline update needed. Mitigated by: `dx` is well-documented and actively maintained.

### 5.3 Decision

**Proceed.** The benefits (multi-platform, simpler deps, idiomatic Rust, type-safe routing) outweigh the risks (small sprint disruption, younger SSR). The hexagonal architecture isolates the blast radius to two crates. The timing is optimal.

---

## Section 6 — Effort Estimate

| Area | Estimate |
|---|---|
| Build tooling (Dioxus.toml, workspace deps, CI) | 2–3 hours |
| Component translation (7 components, ~785 lines) | 4–6 hours |
| Server integration rewrite | 1–2 hours |
| SSR a11y test migration | 1 hour |
| Architecture doc updates | 1–2 hours |
| CONVENTIONS.md + epics updates | 0.5 hours |
| Verification + debugging | 2–3 hours |
| **Total** | **~12–18 hours** |

---

## Section 7 — Implementation Handoff

- **Scope classification: Moderate** (two-crate rewrite + build tooling + doc updates; domain/application/kernel untouched).
- **Recipients:** Developer (full rewrite of `web/` and `server/`); Architect sign-off implicit (this document).
- **Success criteria:**
  1. `dx serve` launches the fullstack app with SSR + hydration.
  2. All 7 components render identically (3-view shell, command palette, stubs).
  3. `a11y_shell_keyflow_tests` pass under the `server` feature (ARIA landmarks, dialog, live-region, registered commands).
  4. `cargo build -p ideapot-web --target wasm32-unknown-unknown --features web` succeeds (WASM-clean).
  5. No domain/kernel/wire/application/adapters code changed.
  6. Tailwind CSS compiles and all design tokens resolve.
  7. architecture.md and epics.md updated with zero D-number/story-ID changes.
- **REQUIRED FOLLOW-UP:** re-run `bmad-check-implementation-readiness` (IR) because architecture.md changed.
- **Story 1.7a status:** stays in `review` — the migration is a substitution within the same scope, not a new story. The a11y gate criteria are framework-agnostic.

---

## Appendix — Invariant Confirmation Checklist

- [x] **Domain/kernel/wire/application/adapters — UNTOUCHED.** Zero lines changed in the determinism spine.
- [x] **D1–D48 substance unchanged.** Only implementation-choice text ("Leptos" → "Dioxus") updated; no decision is revised.
- [x] **No story add/remove/renumber.** Story IDs and epic flow preserved.
- [x] **Axum version aligned.** Dioxus 0.7 uses Axum 0.8 — same pin as current workspace.
- [x] **WASM boundary preserved.** `web` feature (Dioxus) = `hydrate` feature (Leptos): same wasm32 compilation with no adapter deps.
- [x] **SSE/POST transport (D45) — UNCHANGED.** Custom Axum routes compose identically on `dioxus::server::router`.
- [x] **Wire DTO discipline (Pattern 5) — PRESERVED.** Dioxus server functions transport `XxxWire` DTOs, never domain types.
- [x] **Tailwind CSS — COMPATIBLE.** Dioxus RSX `class:` attributes are scanner-visible; `@source` path unchanged.
- [x] **Forward-only dependency flow.** Nothing reorders E1→E11 or pushes work into a later epic.
