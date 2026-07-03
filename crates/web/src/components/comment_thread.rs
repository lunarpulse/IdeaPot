use dioxus::prelude::*;

use crate::components::comment_card::CommentCard;
use crate::components::comment_composer::CommentComposer;
use crate::components::document_view::CommentSelection;
use crate::routes::{load_comments, CommentPayload};

/// Canonical empty-state prompt shared by comment-related panels.
/// Dev Note 20: silence-by-design for a valid artifact with zero comments.
pub const COMMENT_EMPTY_STATE_PROMPT: &str =
    "Select text in the document and press `c` to start a conversation.";

#[derive(Props, PartialEq, Clone)]
pub struct CommentThreadProps {
    pub artifact_id: String,
}

#[component]
pub fn CommentThread(props: CommentThreadProps) -> Element {
    let ctx = use_context::<CommentSelection>();
    let artifact_id = props.artifact_id.clone();
    let reload = ctx.reload_comments;
    let comments = use_resource(use_reactive!(|artifact_id, reload| async move {
        let _ = reload;
        if artifact_id.is_empty() {
            return Ok(Vec::<CommentPayload>::new());
        }
        load_comments(artifact_id).await
    }));

    let error: Option<String> = match &*comments.read() {
        Some(Err(e)) => Some(e.to_string()),
        _ => None,
    };

    let grouped = match &*comments.read() {
        Some(Ok(list)) => list.clone(),
        _ => Vec::new(),
    };

    rsx! {
        div { class: "flex h-full flex-col gap-4",
            CommentComposer {
                artifact_id: props.artifact_id.clone(),
                selection: ctx.selection,
            }
            if let Some(e) = error {
                div { class: "flex flex-1 items-center justify-center text-center",
                    p { class: "text-ui text-ink",
                        "Failed to load comments: {e}"
                    }
                }
            } else if grouped.is_empty() {
                div { class: "flex flex-1 items-center justify-center text-center",
                    p { class: "text-ui text-ink-faint",
                        "{COMMENT_EMPTY_STATE_PROMPT}"
                    }
                }
            } else {
                div { class: "flex flex-col gap-4",
                    for group in group_by_anchor(grouped) {
                        div { key: "{group.0}",
                            h3 { class: "text-ui-label text-ink-soft uppercase", "{group.0}" }
                            div { class: "flex flex-col gap-2",
                                for summary in group.1 {
                                    CommentCard { summary: summary.clone() }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn group_by_anchor(comments: Vec<CommentPayload>) -> Vec<(String, Vec<CommentPayload>)> {
    use std::collections::BTreeMap;
    let mut map: BTreeMap<String, Vec<CommentPayload>> = BTreeMap::new();
    for c in comments {
        map.entry(c.anchor_id.clone()).or_default().push(c);
    }
    map.into_iter().collect()
}
