use dioxus::prelude::*;

use crate::components::document_view::{CommentSelection, SelectionInfo};
use crate::routes::{post_comment, preview_comment, TextPositionPayload, TextQuotePayload};

#[derive(Props, PartialEq, Clone)]
pub struct CommentComposerProps {
    pub artifact_id: String,
    pub selection: Signal<Option<SelectionInfo>>,
}

#[component]
pub fn CommentComposer(props: CommentComposerProps) -> Element {
    let ctx = use_context::<CommentSelection>();
    let mut body = use_signal(String::new);
    let mut active_tab = use_signal(|| "write".to_string());
    let mut is_posting = use_signal(|| false);
    let mut preview_error = use_signal(|| None::<String>);

    let preview = use_resource(use_reactive!(|body, active_tab| async move {
        if *active_tab.read_unchecked() == "preview" && !body.read_unchecked().is_empty() {
            match preview_comment((*body.read_unchecked()).clone()).await {
                Ok(html) => {
                    preview_error.set(None);
                    Some(html)
                }
                Err(e) => {
                    preview_error.set(Some(e.to_string()));
                    None
                }
            }
        } else {
            preview_error.set(None);
            None
        }
    }));

    let preview_html = match &*preview.read() {
        Some(Some(html)) => html.clone(),
        _ => String::new(),
    };

    let visible = props.selection.read().is_some() || *ctx.composer_open.read();

    let post = move |_| {
        let Some(selection) = props.selection.read().as_ref().cloned() else {
            return;
        };
        let body_text = body.read().clone();
        if body_text.trim().is_empty() {
            return;
        }
        is_posting.set(true);
        let artifact_id = props.artifact_id.clone();
        let mut reload = ctx.reload_comments;
        spawn(async move {
            let result = post_comment(
                artifact_id,
                body_text,
                selection.anchor_id,
                TextQuotePayload {
                    exact: selection.exact,
                    prefix: selection.prefix,
                    suffix: selection.suffix,
                },
                TextPositionPayload {
                    start: selection.start,
                    end: selection.end,
                },
                None,
            )
            .await;
            is_posting.set(false);
            if result.is_ok() {
                body.set(String::new());
                reload.set(reload.read_unchecked().wrapping_add(1));
            }
        });
    };

    rsx! {
        if visible {
            div { class: "mb-3 flex flex-col gap-2 border-b border-rule pb-3",
                div { class: "flex gap-2 text-ui",
                    button {
                        r#type: "button",
                        class: if active_tab() == "write" {
                            "text-ink border-b border-rule"
                        } else {
                            "text-ink-soft"
                        },
                        onclick: move |_| active_tab.set("write".to_string()),
                        "Write"
                    }
                    button {
                        r#type: "button",
                        class: if active_tab() == "preview" {
                            "text-ink border-b border-rule"
                        } else {
                            "text-ink-soft"
                        },
                        onclick: move |_| active_tab.set("preview".to_string()),
                        "Preview"
                    }
                }
                if active_tab() == "write" {
                    div { class: "flex flex-col gap-2",
                        div { class: "flex items-center gap-1",
                            button {
                                r#type: "button",
                                class: "text-ui-meta text-ink-soft rounded border border-rule px-2 py-0.5 hover:text-ink hover:bg-surface-raised",
                                onclick: move |_| wrap_textarea_selection("**", "**", &mut body),
                                "B"
                            }
                            button {
                                r#type: "button",
                                class: "text-ui-meta text-ink-soft rounded border border-rule px-2 py-0.5 hover:text-ink hover:bg-surface-raised",
                                onclick: move |_| wrap_textarea_selection("_", "_", &mut body),
                                "I"
                            }
                            button {
                                r#type: "button",
                                class: "text-ui-meta text-ink-soft rounded border border-rule px-2 py-0.5 hover:text-ink hover:bg-surface-raised",
                                onclick: move |_| wrap_textarea_selection("[", "](url)", &mut body),
                                "Link"
                            }
                        }
                        textarea {
                            id: "comment-composer-body",
                            class: "w-full rounded border border-rule bg-surface-inset p-2 text-doc-body text-ink",
                            rows: "3",
                            placeholder: "Write a comment…",
                            value: "{body}",
                            oninput: move |ev| body.set(ev.value().clone()),
                        }
                    }
                } else {
                    div { class: "rounded border border-rule bg-surface-inset p-2 text-doc-body text-ink",
                        if let Some(error) = preview_error() {
                            p { class: "text-ui text-error", "Preview failed: {error}" }
                        } else if preview_html.is_empty() {
                            p { class: "text-ui-meta text-ink-faint", "Preview loading…" }
                        } else {
                            div { dangerous_inner_html: "{preview_html}" }
                        }
                    }
                }
                div { class: "flex justify-end",
                    button {
                        r#type: "button",
                        class: "rounded border border-rule bg-surface-raised px-3 py-1 text-ui text-ink hover:bg-surface-inset",
                        disabled: is_posting(),
                        onclick: post,
                        if is_posting() { "Posting…" } else { "Post" }
                    }
                }
            }
        }
    }
}

#[cfg(feature = "web")]
fn wrap_textarea_selection(prefix: &str, suffix: &str, body: &mut Signal<String>) {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::JsValue;

    let fallback = |b: &mut Signal<String>| {
        let text = b.read().clone();
        if text.is_empty() {
            b.set(format!("{prefix}text{suffix}"));
        } else {
            b.set(format!("{prefix}{text}{suffix}"));
        }
    };

    let Some(window) = web_sys::window() else {
        fallback(body);
        return;
    };
    let Some(document) = window.document() else {
        fallback(body);
        return;
    };
    let Some(el) = document
        .query_selector("#comment-composer-body")
        .ok()
        .flatten()
    else {
        fallback(body);
        return;
    };
    let Ok(el) = el.dyn_into::<web_sys::Element>() else {
        fallback(body);
        return;
    };

    let get_prop = |name: &str| -> Option<u32> {
        js_sys::Reflect::get(&el, &JsValue::from_str(name))
            .ok()?
            .as_f64()
            .map(|v| v as u32)
    };

    let start = get_prop("selectionStart").unwrap_or(0) as usize;
    let end = get_prop("selectionEnd").unwrap_or(0) as usize;

    let text = body.read().clone();
    if start > text.len() || end > text.len() || start > end {
        fallback(body);
        return;
    }

    let before = &text[..start];
    let selected = &text[start..end];
    let after = &text[end..];
    let middle = if selected.is_empty() {
        "text"
    } else {
        selected
    };

    let new_text = format!("{before}{prefix}{middle}{suffix}{after}");
    let _ = js_sys::Reflect::set(
        &el,
        &JsValue::from_str("value"),
        &JsValue::from_str(&new_text),
    );
    body.set(new_text);

    let new_start = start + prefix.len();
    let new_end = new_start + middle.len();
    let _ = js_sys::Reflect::set(
        &el,
        &JsValue::from_str("selectionStart"),
        &JsValue::from_f64(new_start as f64),
    );
    let _ = js_sys::Reflect::set(
        &el,
        &JsValue::from_str("selectionEnd"),
        &JsValue::from_f64(new_end as f64),
    );
}

#[cfg(not(feature = "web"))]
fn wrap_textarea_selection(prefix: &str, suffix: &str, body: &mut Signal<String>) {
    let text = body.read().clone();
    if text.is_empty() {
        body.set(format!("{prefix}text{suffix}"));
    } else {
        body.set(format!("{prefix}{text}{suffix}"));
    }
}
