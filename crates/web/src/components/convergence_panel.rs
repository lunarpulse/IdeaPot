use dioxus::prelude::*;

use crate::components::comment_thread::{CommentThread, COMMENT_EMPTY_STATE_PROMPT};

#[derive(Props, PartialEq, Clone)]
pub struct ConvergencePanelProps {
    #[props(default)]
    pub artifact_id: String,
}

#[component]
pub fn ConvergencePanel(props: ConvergencePanelProps) -> Element {
    rsx! {
        div { class: "flex h-full flex-col gap-2 p-4",
            h2 { class: "text-ui-label text-ink-soft uppercase", "Convergence" }
            if props.artifact_id.is_empty() {
                div { class: "flex flex-1 items-center justify-center text-center",
                    p { class: "text-ui text-ink-faint",
                        "{COMMENT_EMPTY_STATE_PROMPT}"
                    }
                }
            } else {
                CommentThread { artifact_id: props.artifact_id.clone() }
            }
        }
    }
}
