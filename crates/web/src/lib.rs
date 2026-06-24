//! IdeaPot web — Leptos WASM hydrate + SSR shared components.
//!
//! Feature split: `hydrate` for WASM client, `ssr` for server rendering.
//! Dependencies: `kernel` + `wire` (+ `application` under `ssr`).

pub mod app;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    use app::App;
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(App);
}
