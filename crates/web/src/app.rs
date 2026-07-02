use dioxus::prelude::*;

use crate::routes::Route;

#[component]
pub fn App() -> Element {
    rsx! {
        document::Link { rel: "stylesheet", href: "/style/tailwind.css" }
        document::Title { "IdeaPot" }
        Router::<Route> {}
    }
}
