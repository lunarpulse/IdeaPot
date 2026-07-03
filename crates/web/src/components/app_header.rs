//! Shared application header (Story 1.7b, Task 4).
//!
//! Owns the invariant chrome rendered on every page: IdeaPot branding, the
//! light/dark theme toggle, and the `⌘K` command-palette trigger. The theme
//! lifecycle (`setup_theme`, `toggle_theme`, `apply_theme_class`,
//! `persist_theme`) moved here from `shell.rs` when the header was extracted —
//! the header is now the only surface that toggles theme, and it must work on
//! every route (not just the workspace).
//!
//! Page-specific controls are NOT here. The workspace density toggle stays in
//! `Shell`; the session-list home adds nothing.

use dioxus::prelude::*;

use crate::routes::ChromeModal;

/// Shared chrome header. Reads `dark_mode` (to render the sun/moon glyph) by
/// value — owned by `AppLayout` and passed down. The `⌘K` trigger reads/opens
/// the palette through the `ChromeModal` context (Story 1.7b review fix) so
/// opening it always closes any active overlay sheet.
#[component]
pub fn AppHeader(dark_mode: Signal<bool>) -> Element {
    let mut chrome = use_context::<ChromeModal>();
    rsx! {
        header { class: "flex items-center justify-between border-b border-rule px-4 py-2",
            span { class: "text-ui-label text-ink", "IdeaPot" }
            div { class: "flex items-center gap-3",
                button {
                    r#type: "button",
                    class: "text-ui text-ink-soft hover:text-ink",
                    title: "Toggle light/dark theme",
                    onclick: move |_| toggle_theme(dark_mode),
                    {if dark_mode() { "☀" } else { "☾" }}
                }
                button {
                    id: "command-palette-trigger",
                    r#type: "button",
                    class: "text-ui text-ink-soft hover:text-ink",
                    title: "Open command palette (⌘K)",
                    aria_expanded: "{chrome.is_palette_open()}",
                    aria_controls: "command-palette-dialog",
                    onclick: move |_| chrome.open_palette(),
                    "⌘K"
                }
            }
        }
    }
}

#[cfg(feature = "web")]
fn toggle_theme(mut dark_mode: Signal<bool>) {
    let next = !*dark_mode.peek();
    dark_mode.set(next);
    apply_theme_class(next);
    persist_theme(next);
}

#[cfg(not(feature = "web"))]
fn toggle_theme(_dark_mode: Signal<bool>) {}

/// On first mount, resolve the initial theme from (in priority order) the
/// `ideapot-theme` localStorage value, then the OS `prefers-color-scheme`.
#[cfg(feature = "web")]
pub(crate) fn setup_theme(mut dark_mode: Signal<bool>) {
    let Some(window) = web_sys::window() else {
        return;
    };

    let prefers_dark = window
        .match_media("(prefers-color-scheme: dark)")
        .ok()
        .flatten()
        .map(|mql| mql.matches())
        .unwrap_or(false);

    let stored = window
        .local_storage()
        .ok()
        .flatten()
        .and_then(|storage| storage.get_item("ideapot-theme").ok().flatten());
    let dark = stored.as_deref() == Some("dark") || (stored.is_none() && prefers_dark);

    dark_mode.set(dark);
    apply_theme_class(dark);
}

#[cfg(feature = "web")]
fn apply_theme_class(dark: bool) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    // `document_element` is the `<html>` element typed as `web_sys::Element`
    // (which owns `class_list`); no `HtmlElement` cast needed.
    let Some(root) = document.document_element() else {
        return;
    };
    if dark {
        let _ = root.class_list().add_1("dark");
    } else {
        let _ = root.class_list().remove_1("dark");
    }
}

#[cfg(feature = "web")]
fn persist_theme(dark: bool) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(storage) = window.local_storage().ok().flatten() else {
        return;
    };
    let _ = storage.set_item("ideapot-theme", if dark { "dark" } else { "light" });
}
