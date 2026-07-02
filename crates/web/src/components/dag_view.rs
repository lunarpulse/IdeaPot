use dioxus::prelude::*;

#[component]
pub fn DagView() -> Element {
    rsx! {
        section { class: "flex h-full items-center justify-center",
            h1 { tabindex: "-1", autofocus: true, class: "text-doc-h2 text-ink",
                "Provenance DAG"
            }
        }
    }
}
