use dioxus::prelude::*;

#[derive(Props, PartialEq, Clone)]
pub struct DocumentViewProps {
    #[props(default)]
    pub html: String,
    #[props(default)]
    pub title: String,
    #[props(default)]
    pub version: u32,
    #[props(default)]
    pub anchor_ids: Vec<String>,
}

#[component]
pub fn DocumentView(props: DocumentViewProps) -> Element {
    let display_title = if props.title.is_empty() { "Untitled" } else { &props.title };
    let aria_label = format!("Document: {display_title} — version {}", props.version);
    let anchor_ids_value = props.anchor_ids.join(",");
    rsx! {
        article {
            class: "mx-auto w-full",
            style: "max-width: var(--reading-measure)",
            aria_label: "{aria_label}",
            "data-anchor-ids": "{anchor_ids_value}",
            h1 {
                tabindex: "-1",
                autofocus: true,
                class: "text-doc-h2 text-ink",
                "{display_title}"
            }
            p { class: "mt-1 text-ui-meta text-ink-faint",
                "Version {props.version}"
            }
            div {
                class: "document-body mt-4 text-doc-body text-doc-ink",
                dangerous_inner_html: "{props.html}"
            }
        }
    }
}
