use dioxus::prelude::*;

use crate::components::document_view::CommentSelection;
use crate::routes::CommentPayload;

#[derive(Props, PartialEq, Clone)]
pub struct CommentCardProps {
    pub summary: CommentPayload,
}

#[component]
pub fn CommentCard(props: CommentCardProps) -> Element {
    let mut ctx = use_context::<CommentSelection>();
    let anchor_id = props.summary.anchor_id.clone();
    let anchor_id_enter = anchor_id.clone();
    let anchor_id_click = anchor_id.clone();

    rsx! {
        div {
            class: "cursor-pointer rounded border border-rule bg-surface-raised p-3",
            onmouseenter: move |_| {
                ctx.focused_anchor.set(Some(anchor_id_enter.clone()));
            },
            onmouseleave: move |_| {
                ctx.focused_anchor.set(None);
            },
            onclick: move |_| {
                ctx.focused_anchor.set(Some(anchor_id_click.clone()));
                scroll_to_anchor(&anchor_id_click);
            },
            div { class: "flex items-center justify-between",
                span { class: "text-ui-label text-ink-soft", "{props.summary.author_id}" }
                span { class: "text-ui-meta text-ink-faint", "{format_timestamp(props.summary.recorded_at)}" }
            }
            div { class: "mt-1 text-ui-meta text-ink-soft", "Anchor: {props.summary.anchor_id}" }
            div {
                class: "mt-2 text-doc-body text-ink",
                dangerous_inner_html: "{props.summary.body_html}"
            }
        }
    }
}

fn format_timestamp(millis: i64) -> String {
    let total_seconds = millis.div_euclid(1000);
    let days = total_seconds.div_euclid(86400);
    let rem_seconds = total_seconds.rem_euclid(86400);
    let hours = (rem_seconds / 3600) as u32;
    let minutes = ((rem_seconds % 3600) / 60) as u32;

    // Howard Hinnant's civil_from_days algorithm (pure-integer, dependency-free).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    if m <= 2 {
        y += 1;
    }

    format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, hours, minutes)
}

#[cfg(feature = "web")]
fn scroll_to_anchor(anchor_id: &str) {
    use wasm_bindgen::JsCast;

    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let selector = format!("[data-anchor-id=\"{anchor_id}\"]");
    if let Ok(Some(el)) = document.query_selector(&selector) {
        if let Ok(el) = el.dyn_into::<web_sys::Element>() {
            let _ = el.scroll_into_view();
        }
    }
}

#[cfg(not(feature = "web"))]
fn scroll_to_anchor(_anchor_id: &str) {}
