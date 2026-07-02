use dioxus::prelude::*;

use crate::components::command_palette::{Command, CommandPalette, CommandRegistry};
use crate::components::consensus_rail::ConsensusRail;
use crate::components::convergence_panel::ConvergencePanel;
use crate::components::dag_view::DagView;
use crate::components::document_view::DocumentView;
use crate::components::outline_rail::OutlineRail;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ActiveView {
    Document,
    Dag,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Density {
    Clean,
    Work,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SheetPanel {
    Outline,
    Convergence,
}

#[component]
pub fn Shell(#[props(default)] initial_palette_open: bool) -> Element {
    let active_view = use_signal(|| ActiveView::Document);
    let mut density = use_signal(|| Density::Clean);
    let mut palette_open = use_signal(move || initial_palette_open);
    let mut sheet_open = use_signal(|| None::<SheetPanel>);
    let dark_mode = use_signal(|| false);

    let commands = use_signal(|| Vec::<Command>::new());
    let registry = CommandRegistry::new(commands);
    use_context_provider(|| registry);
    register_nav_commands(&registry, active_view, palette_open);

    #[cfg(feature = "web")]
    setup_shell_keyboard(palette_open, active_view, sheet_open);
    #[cfg(feature = "web")]
    setup_theme(dark_mode);

    let mut open_sheet = move |panel: SheetPanel| {
        palette_open.set(false);
        sheet_open.set(Some(panel));
    };
    let mut close_sheet = move || sheet_open.set(None);

    rsx! {
        div { class: "flex h-screen flex-col bg-surface-page font-ui text-ink",
            // ---- global chrome ----
            header { class: "flex items-center justify-between border-b border-rule px-4 py-2",
                span { class: "text-ui-label text-ink", "IdeaPot" }
                div { class: "flex items-center gap-3",
                    button {
                        r#type: "button",
                        class: "text-ui text-ink-soft hover:text-ink",
                        onclick: move |_| {
                            density.with_mut(|d| {
                                *d = match *d {
                                    Density::Clean => Density::Work,
                                    Density::Work => Density::Clean,
                                }
                            });
                        },
                        {match density() {
                            Density::Clean => "Clean",
                            Density::Work => "Work",
                        }}
                        " ⇄"
                    }
                    span { class: "text-ui-meta text-ink-faint", title: "Notifications (placeholder)",
                        "○"
                    }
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
                        aria_expanded: "{palette_open}",
                        aria_controls: "command-palette-dialog",
                        onclick: move |_| {
                            sheet_open.set(None);
                            palette_open.set(true);
                        },
                        "⌘K"
                    }
                }
            }

            // ---- 4-column workspace ----
            div { class: "flex flex-1 overflow-hidden",
                // Outline rail
                nav {
                    aria_label: "Outline",
                    class: "hidden w-[212px] shrink-0 overflow-auto border-r border-rule lg:block",
                    OutlineRail {}
                }
                div { class: "hidden border-r border-rule md:flex md:w-[48px] md:shrink-0 md:items-start md:justify-center md:py-2 lg:hidden",
                    button {
                        r#type: "button",
                        class: "text-ui text-ink-soft hover:text-ink",
                        title: "Open outline",
                        aria_label: "Open outline",
                        aria_haspopup: "dialog",
                        onclick: move |_| open_sheet(SheetPanel::Outline),
                        "☰"
                    }
                }

                // Document column or DAG lens
                main {
                    class: "flex-1 overflow-auto p-doc-padding",
                    tabindex: "-1",
                    if active_view() == ActiveView::Document {
                        DocumentView {}
                    }
                    if active_view() == ActiveView::Dag {
                        DagView {}
                    }
                }

                // Consensus rail
                div { class: "hidden w-[14px] shrink-0 lg:block",
                    ConsensusRail {}
                }

                // Convergence panel
                aside {
                    aria_label: "Convergence",
                    class: "hidden w-[332px] shrink-0 flex-col overflow-auto border-l border-rule lg:flex",
                    ConvergencePanel {}
                }
            }

            // ---- bottom action bar (mobile only) ----
            div { class: "flex items-center justify-around border-t border-rule py-2 md:hidden",
                button {
                    r#type: "button",
                    class: "text-ui text-ink-soft hover:text-ink",
                    aria_label: "Open outline",
                    aria_haspopup: "dialog",
                    onclick: move |_| open_sheet(SheetPanel::Outline),
                    "☰ Outline"
                }
                button {
                    r#type: "button",
                    class: "text-ui text-ink-soft hover:text-ink",
                    aria_label: "Open convergence panel",
                    aria_haspopup: "dialog",
                    onclick: move |_| open_sheet(SheetPanel::Convergence),
                    "⇄ Convergence"
                }
            }

            // ---- overlay sheets ----
            if sheet_open() == Some(SheetPanel::Outline) {
                div {
                    class: "fixed inset-0 z-40 bg-ink/40 md:bg-ink/20",
                    aria_hidden: "true",
                    onclick: move |_| close_sheet(),
                }
                div {
                    id: "outline-sheet",
                    role: "dialog",
                    aria_modal: "true",
                    aria_label: "Outline",
                    class: "fixed inset-y-0 left-0 z-50 flex w-full flex-col overflow-auto bg-surface-raised md:w-[280px] md:border-r md:border-rule",
                    div { class: "flex items-center justify-end border-b border-rule p-2 md:hidden",
                        button {
                            r#type: "button",
                            class: "text-ui text-ink-soft hover:text-ink",
                            aria_label: "Close outline",
                            onclick: move |_| close_sheet(),
                            "✕"
                        }
                    }
                    OutlineRail {}
                }
            }
            if sheet_open() == Some(SheetPanel::Convergence) {
                div {
                    class: "fixed inset-0 z-40 bg-ink/40 md:bg-ink/20",
                    aria_hidden: "true",
                    onclick: move |_| close_sheet(),
                }
                div {
                    id: "convergence-sheet",
                    role: "dialog",
                    aria_modal: "true",
                    aria_label: "Convergence",
                    class: "fixed inset-y-0 right-0 z-50 flex w-full flex-col overflow-auto bg-surface-raised md:w-[332px] md:border-l md:border-rule",
                    div { class: "flex items-center justify-end border-b border-rule p-2 md:hidden",
                        button {
                            r#type: "button",
                            class: "text-ui text-ink-soft hover:text-ink",
                            aria_label: "Close convergence panel",
                            onclick: move |_| close_sheet(),
                            "✕"
                        }
                    }
                    ConvergencePanel {}
                }
            }

            // ---- aria-live region ----
            div { aria_live: "polite", class: "sr-only" }

            // ---- command palette ----
            CommandPalette { open: palette_open }
        }
    }
}

fn register_nav_commands(
    registry: &CommandRegistry,
    mut active_view: Signal<ActiveView>,
    palette_open: Signal<bool>,
) {
    let go_document = Callback::new(move |_| {
        active_view.set(ActiveView::Document);
        focus_active_heading();
    });
    let go_dag = Callback::new(move |_| {
        active_view.set(ActiveView::Dag);
        focus_active_heading();
    });
    let go_home = Callback::new(move |_| {
        active_view.set(ActiveView::Document);
    });
    let go_inbox = Callback::new(move |_: ()| {});
    let go_settings = Callback::new(move |_: ()| {});

    let _ = palette_open;
    registry.register(Command {
        id: "nav-home",
        shortcut: "g h",
        label: "Go to Home",
        action: go_home,
    });
    registry.register(Command {
        id: "nav-document",
        shortcut: "g e",
        label: "Go to Document",
        action: go_document,
    });
    registry.register(Command {
        id: "nav-dag",
        shortcut: "g d",
        label: "Go to DAG",
        action: go_dag,
    });
    registry.register(Command {
        id: "nav-inbox",
        shortcut: "g i",
        label: "Go to Inbox",
        action: go_inbox,
    });
    registry.register(Command {
        id: "nav-settings",
        shortcut: "g ,",
        label: "Go to Settings",
        action: go_settings,
    });
}

#[cfg(feature = "web")]
fn focus_active_heading() {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else { return };
    let Some(document) = window.document() else { return };
    if let Ok(Some(heading)) = document.query_selector("main h1[tabindex=\"-1\"]") {
        if let Ok(el) = heading.dyn_into::<web_sys::HtmlElement>() {
            let _ = el.focus();
        }
    }
}

#[cfg(not(feature = "web"))]
fn focus_active_heading() {}

#[cfg(feature = "web")]
fn focus_is_in_text_input() -> bool {
    let Some(window) = web_sys::window() else { return false };
    let Some(document) = window.document() else { return false };
    let Some(active) = document.active_element() else { return false };
    match active.tag_name().to_ascii_lowercase().as_str() {
        "input" | "textarea" | "select" => true,
        _ => active.get_attribute("contenteditable").is_some(),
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

#[cfg(feature = "web")]
fn setup_shell_keyboard(
    mut palette_open: Signal<bool>,
    mut active_view: Signal<ActiveView>,
    mut sheet_open: Signal<Option<SheetPanel>>,
) {
    use std::cell::Cell;
    use std::rc::Rc;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;

    let last_g: Rc<Cell<Option<f64>>> = Rc::new(Cell::new(None));

    let closure = Closure::wrap(Box::new({
        let lg = last_g.clone();
        move |ev: web_sys::KeyboardEvent| {
            let key = ev.key();

            if (ev.meta_key() || ev.ctrl_key()) && key == "k" {
                ev.prevent_default();
                sheet_open.set(None);
                let current = *palette_open.peek();
                palette_open.set(!current);
                return;
            }

            if key == "Escape" {
                palette_open.set(false);
                sheet_open.set(None);
                return;
            }

            if focus_is_in_text_input() {
                return;
            }

            let now = js_sys::Date::now();
            if key == "g" && !ev.meta_key() && !ev.ctrl_key() && !ev.alt_key() {
                lg.set(Some(now));
                return;
            }
            if let Some(t) = lg.get() {
                if now - t < 500.0 {
                    let matched = match key.as_str() {
                        "h" => {
                            active_view.set(ActiveView::Document);
                            sheet_open.set(None);
                            true
                        }
                        "e" => {
                            active_view.set(ActiveView::Document);
                            sheet_open.set(None);
                            focus_active_heading();
                            true
                        }
                        "d" => {
                            active_view.set(ActiveView::Dag);
                            sheet_open.set(None);
                            focus_active_heading();
                            true
                        }
                        "i" | "," => true,
                        _ => false,
                    };
                    if matched {
                        lg.set(None);
                        return;
                    }
                }
                lg.set(None);
            }
        }
    }) as Box<dyn FnMut(_)>);

    let window = web_sys::window().unwrap();
    let _ = window.add_event_listener_with_callback("keydown", closure.as_ref().unchecked_ref());
    closure.forget();
}

#[cfg(feature = "web")]
fn setup_theme(mut dark_mode: Signal<bool>) {
    let Some(window) = web_sys::window() else { return };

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
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else { return };
    let Some(document) = window.document() else { return };
    let Some(root) = document.document_element() else { return };
    let Ok(html) = root.dyn_into::<web_sys::HtmlElement>() else { return };
    if dark {
        let _ = html.class_list().add_1("dark");
    } else {
        let _ = html.class_list().remove_1("dark");
    }
}

#[cfg(feature = "web")]
fn persist_theme(dark: bool) {
    let Some(window) = web_sys::window() else { return };
    let Some(storage) = window.local_storage().ok().flatten() else { return };
    let _ = storage.set_item("ideapot-theme", if dark { "dark" } else { "light" });
}
