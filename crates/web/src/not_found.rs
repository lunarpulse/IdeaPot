//! The screen for an address that leads to no page. It names nothing the
//! address carried (the segments are not shown) and answers with HTTP 404.

use dioxus::prelude::*;

use crate::i18n::{use_text, Msg};
use crate::routes::Route;

/// Route component of the catch-all route.
#[component]
pub(crate) fn NotFound(segments: Vec<String>) -> Element {
    // The address is deliberately not read: nothing of it is rendered.
    let _ = segments;
    let t = use_text();
    #[cfg(feature = "server")]
    dioxus::fullstack::FullstackContext::commit_http_status(
        dioxus::fullstack::StatusCode::NOT_FOUND,
        None,
    );
    rsx! {
        main { class: "screen",
            div { class: "screen-column",
                h1 { class: "type-heading", "{t.get(Msg::NotFoundHeading)}" }
                p { "{t.get(Msg::NotFoundBody)}" }
                div { class: "action-row",
                    Link { to: Route::Home {}, class: "link-control", "{t.get(Msg::GoHome)}" }
                }
            }
        }
    }
}
