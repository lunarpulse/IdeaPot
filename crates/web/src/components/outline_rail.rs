use dioxus::prelude::*;

#[component]
pub fn OutlineRail() -> Element {
    rsx! {
        div { class: "flex h-full flex-col gap-2 p-4",
            h2 { class: "text-ui-label text-ink-soft uppercase", "Outline" }
            ul { class: "flex flex-col gap-1",
                li { class: "text-ui text-ink-soft", "Section placeholder" }
                li { class: "text-ui text-ink-faint", "Section placeholder" }
                li { class: "text-ui text-ink-faint", "Section placeholder" }
            }
        }
    }
}
