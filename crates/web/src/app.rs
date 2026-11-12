use dioxus::prelude::*;

use crate::routes::Route;

#[component]
pub fn App() -> Element {
    let locale = use_server_cached(crate::i18n::request_locale);
    use_context_provider(|| locale);
    rsx! {
        document::Link { rel: "stylesheet", href: "/style/tailwind.css" }
        Router::<Route> {}
    }
}
