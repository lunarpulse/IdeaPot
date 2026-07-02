use dioxus::prelude::*;

use crate::components::Shell;

#[derive(Routable, Clone, PartialEq)]
enum Route {
    #[route("/")]
    Home {},
}

#[component]
pub fn App() -> Element {
    rsx! {
        document::Link { rel: "stylesheet", href: "/style/tailwind.css" }
        document::Title { "IdeaPot" }
        Router::<Route> {}
    }
}

#[component]
fn Home() -> Element {
    rsx! { Shell {} }
}
