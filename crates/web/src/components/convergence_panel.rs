use dioxus::prelude::*;

#[component]
pub fn ConvergencePanel() -> Element {
    rsx! {
        div { class: "flex h-full flex-col gap-2 p-4",
            h2 { class: "text-ui-label text-ink-soft uppercase", "Convergence" }
            p { class: "text-ui text-ink-faint", "Panel placeholder." }
        }
    }
}
