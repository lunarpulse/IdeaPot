use dioxus::prelude::*;

#[component]
pub fn ConsensusRail() -> Element {
    rsx! {
        div {
            class: "h-full w-full border-x border-rule bg-surface-base",
            aria_hidden: "true",
        }
    }
}
