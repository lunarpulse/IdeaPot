use dioxus::prelude::*;

use crate::routes::Route;

#[component]
pub fn App() -> Element {
    let locale = use_server_cached(crate::i18n::request_locale);
    use_context_provider(|| locale);
    let identity = use_server_cached(crate::app_shell::request_identity);
    use_context_provider(|| identity);
    // The browser's work mode: above the router, so no move between screens
    // and no access re-check of the shell frame changes it.
    let mode = use_server_cached(crate::work_mode::request_work_mode);
    let chosen = use_signal(|| mode);
    use_context_provider(|| crate::work_mode::WorkModeState { chosen });
    crate::client_ready::use_client_ready_marker();
    rsx! {
        document::Link { rel: "stylesheet", href: "/style/tailwind.css" }
        Router::<Route> {}
    }
}
