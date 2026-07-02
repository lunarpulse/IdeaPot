use dioxus::prelude::*;

#[component]
pub fn DocumentView() -> Element {
    rsx! {
        article { class: "mx-auto w-full", style: "max-width: var(--reading-measure)",
            h1 { tabindex: "-1", autofocus: true, class: "text-doc-h2 text-ink",
                "Document"
            }
            p { class: "mt-4 text-doc-body text-doc-ink",
                "Document content placeholder."
            }
        }
    }
}
