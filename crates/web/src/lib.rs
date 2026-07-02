//! IdeaPot web — Leptos WASM hydrate + SSR shared components.
//!
//! Feature split: `hydrate` for WASM client, `ssr` for server rendering.
//! Dependencies: `kernel` + `wire` (+ `application` under `ssr`).

pub mod app;
pub mod components;

/// SSR a11y structural assertions for the shell key flow (Story 1.7a, AC3).
/// Compiled + run only under the `ssr` feature; invoked by the xtask
/// `A11yShellKeyflow` gate via `cargo test -p ideapot-web --features ssr`.
#[cfg(all(test, feature = "ssr"))]
mod a11y_shell_keyflow_tests;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    use app::App;
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(App);
}
