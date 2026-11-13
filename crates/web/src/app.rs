use dioxus::prelude::*;

use crate::routes::Route;

#[component]
pub fn App() -> Element {
    let locale = use_server_cached(crate::i18n::request_locale);
    use_context_provider(|| locale);
    let identity = use_server_cached(crate::app_shell::request_identity);
    use_context_provider(|| identity);
    crate::client_ready::use_client_ready_marker();
    rsx! {
        document::Link { rel: "stylesheet", href: "/style/tailwind.css" }
        Router::<Route> {}
    }
}
