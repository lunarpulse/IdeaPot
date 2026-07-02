//! 3-view shell layout (Story 1.7a, AC2).
//!
//! The shell renders the 4-column desktop workspace (rail · document · Consensus
//! Rail · Convergence panel), with the DAG as a toggled third view. It owns the
//! command registry, view-state signals, and the global keyboard listeners.
//!
//! ARIA landmarks: `<nav aria-label="Outline">`, `<main>`, `<aside
//! aria-label="Convergence">`, plus an `aria-live` region and the command
//! palette dialog. The layout collapses responsively (tablet/mobile):
//! desktop (`>= lg`) shows the full 4-column grid; tablet (`md`) collapses the
//! outline rail to a launcher icon and moves the Convergence panel into an
//! overlay sheet; mobile (`< md`) is document-first with Outline/Convergence
//! reachable as full-screen sheets from a bottom action bar.

use leptos::prelude::*;

use crate::components::command_palette::{Command, CommandPalette, CommandRegistry};
use crate::components::consensus_rail::ConsensusRail;
use crate::components::convergence_panel::ConvergencePanel;
use crate::components::dag_view::DagView;
use crate::components::document_view::DocumentView;
use crate::components::outline_rail::OutlineRail;

/// Which view occupies the document column.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ActiveView {
    Document,
    Dag,
}

/// `Clean ⇄ Work` density register (stub — no CSS effect in the skeleton).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Density {
    Clean,
    Work,
}

/// Which overlay sheet is open on tablet/mobile (one level deep — never two;
/// mutually exclusive with the command palette). `None` = no sheet open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SheetPanel {
    Outline,
    Convergence,
}

/// The 3-view shell. Owns the command registry and view state; renders the
/// responsive 4-column layout, global chrome, aria-live region, and palette.
///
/// `initial_palette_open` exists so the a11y SSR gate can render the palette
/// open and assert `role="dialog"` + the registered commands in one render.
#[component]
pub fn Shell(#[prop(default = false)] initial_palette_open: bool) -> impl IntoView {
    let active_view = RwSignal::new(ActiveView::Document);
    let density = RwSignal::new(Density::Clean);
    let palette_open = RwSignal::new(initial_palette_open);
    let sheet_open = RwSignal::new(None::<SheetPanel>);
    let dark_mode = RwSignal::new(false);

    // Command registry — provided to all descendants via context.
    let registry = CommandRegistry::new();
    provide_context(registry);
    register_nav_commands(&registry, active_view, palette_open);

    // Hydrate-only: global keyboard listeners (⌘K, Esc, chord `g X`) and theme.
    #[cfg(feature = "hydrate")]
    setup_shell_keyboard(palette_open, active_view, sheet_open);
    #[cfg(feature = "hydrate")]
    setup_theme(dark_mode);

    let open_sheet = move |panel: SheetPanel| {
        palette_open.set(false);
        sheet_open.set(Some(panel));
    };
    let close_sheet = move || sheet_open.set(None);

    view! {
        <div class="flex h-screen flex-col bg-surface-page font-ui text-ink">
            // ---- global chrome ----
            <header class="flex items-center justify-between border-b border-rule px-4 py-2">
                <span class="text-ui-label text-ink">"IdeaPot"</span>
                <div class="flex items-center gap-3">
                    <button
                        type="button"
                        class="text-ui text-ink-soft hover:text-ink"
                        on:click=move |_| {
                            density.update(|d| {
                                *d = match *d {
                                    Density::Clean => Density::Work,
                                    Density::Work => Density::Clean,
                                }
                            });
                        }
                    >
                        {move || match density.get() {
                            Density::Clean => "Clean",
                            Density::Work => "Work",
                        }}
                        " ⇄"
                    </button>
                    <span class="text-ui-meta text-ink-faint" title="Notifications (placeholder)">
                        "○"
                    </span>
                    <button
                        type="button"
                        class="text-ui text-ink-soft hover:text-ink"
                        title="Toggle light/dark theme"
                        on:click=move |_| toggle_theme(dark_mode)
                    >
                        {move || if dark_mode.get() { "☀" } else { "☾" }}
                    </button>
                    <button
                        id="command-palette-trigger"
                        type="button"
                        class="text-ui text-ink-soft hover:text-ink"
                        title="Open command palette (⌘K)"
                        aria-expanded=move || palette_open.get().to_string()
                        aria-controls="command-palette-dialog"
                        on:click=move |_| {
                            sheet_open.set(None);
                            palette_open.set(true);
                        }
                    >
                        "⌘K"
                    </button>
                </div>
            </header>

            // ---- 4-column workspace ----
            <div class="flex flex-1 overflow-hidden">
                // Outline rail: full at desktop (>= lg), launcher icon at tablet
                // (md..lg), hidden at mobile (< md; reachable via bottom bar).
                <nav
                    aria-label="Outline"
                    class="hidden w-[212px] shrink-0 overflow-auto border-r border-rule lg:block"
                >
                    <OutlineRail/>
                </nav>
                <div class="hidden border-r border-rule md:flex md:w-[48px] md:shrink-0 md:items-start md:justify-center md:py-2 lg:hidden">
                    <button
                        type="button"
                        class="text-ui text-ink-soft hover:text-ink"
                        title="Open outline"
                        aria-label="Open outline"
                        aria-haspopup="dialog"
                        on:click=move |_| open_sheet(SheetPanel::Outline)
                    >
                        "☰"
                    </button>
                </div>

                // Document column (fluid, 64ch content) — or the DAG lens.
                <main
                    class="flex-1 overflow-auto p-doc-padding"
                    tabindex="-1"
                >
                    <Show when=move || active_view.get() == ActiveView::Document>
                        <DocumentView/>
                    </Show>
                    <Show when=move || active_view.get() == ActiveView::Dag>
                        <DagView/>
                    </Show>
                </main>

                // Consensus rail (hidden below lg).
                <div class="hidden w-[14px] shrink-0 lg:block">
                    <ConsensusRail/>
                </div>

                // Convergence panel (hidden below lg — reachable via sheet at md, bottom bar at sm).
                <aside
                    aria-label="Convergence"
                    class="hidden w-[332px] shrink-0 flex-col overflow-auto border-l border-rule lg:flex"
                >
                    <ConvergencePanel/>
                </aside>
            </div>

            // ---- bottom action bar (mobile only, < md) ----
            <div class="flex items-center justify-around border-t border-rule py-2 md:hidden">
                <button
                    type="button"
                    class="text-ui text-ink-soft hover:text-ink"
                    aria-label="Open outline"
                    aria-haspopup="dialog"
                    on:click=move |_| open_sheet(SheetPanel::Outline)
                >
                    "☰ Outline"
                </button>
                <button
                    type="button"
                    class="text-ui text-ink-soft hover:text-ink"
                    aria-label="Open convergence panel"
                    aria-haspopup="dialog"
                    on:click=move |_| open_sheet(SheetPanel::Convergence)
                >
                    "⇄ Convergence"
                </button>
            </div>

            // ---- overlay sheets (tablet: right/left panel; mobile: full-screen) ----
            // One level deep — never stacks with the command palette or another sheet.
            <Show when=move || sheet_open.get() == Some(SheetPanel::Outline)>
                <div
                    class="fixed inset-0 z-40 bg-ink/40 md:bg-ink/20"
                    aria-hidden="true"
                    on:click=move |_| close_sheet()
                ></div>
                <div
                    id="outline-sheet"
                    role="dialog"
                    aria-modal="true"
                    aria-label="Outline"
                    class="fixed inset-y-0 left-0 z-50 flex w-full flex-col overflow-auto bg-surface-raised md:w-[280px] md:border-r md:border-rule"
                >
                    <div class="flex items-center justify-end border-b border-rule p-2 md:hidden">
                        <button
                            type="button"
                            class="text-ui text-ink-soft hover:text-ink"
                            aria-label="Close outline"
                            on:click=move |_| close_sheet()
                        >
                            "✕"
                        </button>
                    </div>
                    <OutlineRail/>
                </div>
            </Show>
            <Show when=move || sheet_open.get() == Some(SheetPanel::Convergence)>
                <div
                    class="fixed inset-0 z-40 bg-ink/40 md:bg-ink/20"
                    aria-hidden="true"
                    on:click=move |_| close_sheet()
                ></div>
                <div
                    id="convergence-sheet"
                    role="dialog"
                    aria-modal="true"
                    aria-label="Convergence"
                    class="fixed inset-y-0 right-0 z-50 flex w-full flex-col overflow-auto bg-surface-raised md:w-[332px] md:border-l md:border-rule"
                >
                    <div class="flex items-center justify-end border-b border-rule p-2 md:hidden">
                        <button
                            type="button"
                            class="text-ui text-ink-soft hover:text-ink"
                            aria-label="Close convergence panel"
                            on:click=move |_| close_sheet()
                        >
                            "✕"
                        </button>
                    </div>
                    <ConvergencePanel/>
                </div>
            </Show>

            // ---- aria-live region (future announcements) ----
            <div aria-live="polite" class="sr-only"></div>

            // ---- command palette ----
            <CommandPalette open=palette_open/>
        </div>
    }
}

/// Register the initial navigation chords into the palette.
///
/// These are the first entries; every later primary-action story adds its own
/// (UX-DR27 Definition-of-Done rule).
fn register_nav_commands(
    registry: &CommandRegistry,
    active_view: RwSignal<ActiveView>,
    palette_open: RwSignal<bool>,
) {
    let go_document = Callback::new(move |_: ()| {
        active_view.set(ActiveView::Document);
        focus_active_heading();
    });
    let go_dag = Callback::new(move |_: ()| {
        active_view.set(ActiveView::Dag);
        focus_active_heading();
    });
    // Stubs: real destinations arrive in later stories (1.7b, 3.6, 11.1).
    let go_home = Callback::new(move |_: ()| {
        active_view.set(ActiveView::Document);
    });
    let go_inbox = Callback::new(move |_: ()| {});
    let go_settings = Callback::new(move |_: ()| {});

    let _ = palette_open; // palette signal captured for completeness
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

/// Move focus to the active view's primary heading after a view switch
/// (Dev Note #10, UX-DR31) — the heading is the `h1[tabindex="-1"]` inside
/// whichever of `DocumentView`/`DagView` is currently mounted by `<Show>`.
#[cfg(feature = "hydrate")]
fn focus_active_heading() {
    use leptos::web_sys;
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    if let Ok(Some(heading)) = document.query_selector("main h1[tabindex=\"-1\"]") {
        if let Ok(el) = heading.dyn_into::<web_sys::HtmlElement>() {
            let _ = el.focus();
        }
    }
}

#[cfg(not(feature = "hydrate"))]
fn focus_active_heading() {}

/// True when the currently focused element is a text-entry control (input,
/// textarea, or `contenteditable`) — used to suppress the `g X` chord so
/// typing in the command-palette search box (or any future text field) can't
/// accidentally trigger a view switch.
#[cfg(feature = "hydrate")]
fn focus_is_in_text_input() -> bool {
    use leptos::web_sys;
    let Some(window) = web_sys::window() else {
        return false;
    };
    let Some(document) = window.document() else {
        return false;
    };
    let Some(active) = document.active_element() else {
        return false;
    };
    match active.tag_name().to_ascii_lowercase().as_str() {
        "input" | "textarea" | "select" => true,
        _ => active.get_attribute("contenteditable").is_some(),
    }
}

/// Toggle the manual dark/light override, persist it to `localStorage`, and
/// sync the `<html>` class list (Task 4: "Provide a manual toggle stored in
/// `localStorage` that overrides the system preference").
#[cfg(feature = "hydrate")]
fn toggle_theme(dark_mode: RwSignal<bool>) {
    let next = !dark_mode.get_untracked();
    dark_mode.set(next);
    apply_theme_class(next);
    persist_theme(next);
}

#[cfg(not(feature = "hydrate"))]
fn toggle_theme(_dark_mode: RwSignal<bool>) {}

// ===========================================================================
// Hydrate-only: global keyboard + theme. All `web_sys`/`js_sys` access is here;
// none of this compiles into the SSR binary. (Dev Note #17.)
// ===========================================================================

#[cfg(feature = "hydrate")]
fn setup_shell_keyboard(
    palette_open: RwSignal<bool>,
    active_view: RwSignal<ActiveView>,
    sheet_open: RwSignal<Option<SheetPanel>>,
) {
    use leptos::ev;
    use leptos::leptos_dom::helpers::window_event_listener;

    // Pending `g` chord timestamp (cleared after 500ms or a non-matching key).
    let last_g = RwSignal::new(None::<f64>);

    let po = palette_open;
    let av = active_view;
    let so = sheet_open;
    let lg = last_g;
    let handle = window_event_listener(ev::keydown, move |ev: leptos::web_sys::KeyboardEvent| {
        let key = ev.key();

        // ⌘K / Ctrl+K — toggle the palette (works even while typing elsewhere;
        // it's the escape hatch to everything else).
        if (ev.meta_key() || ev.ctrl_key()) && key == "k" {
            ev.prevent_default();
            so.set(None);
            po.update(|o| *o = !*o);
            return;
        }

        // Esc — close the palette or any open sheet (overlays close on Esc).
        if key == "Escape" {
            po.set(false);
            so.set(None);
            return;
        }

        // Suppress the `g X` chord while focus is in a text-entry control —
        // typing "go"/"get" in the palette search box must not switch views.
        if focus_is_in_text_input() {
            return;
        }

        // Chord `g X` — two keys within 500ms. No action on `g` alone.
        let now = js_sys::Date::now();
        if key == "g" && !ev.meta_key() && !ev.ctrl_key() && !ev.alt_key() {
            lg.set(Some(now));
            return;
        }
        if let Some(t) = lg.get() {
            if now - t < 500.0 {
                let matched = match key.as_str() {
                    "h" => {
                        av.set(ActiveView::Document);
                        so.set(None);
                        true
                    }
                    "e" => {
                        av.set(ActiveView::Document);
                        so.set(None);
                        focus_active_heading();
                        true
                    }
                    "d" => {
                        av.set(ActiveView::Dag);
                        so.set(None);
                        focus_active_heading();
                        true
                    }
                    "i" | "," => true, // stub destinations
                    _ => false,
                };
                if matched {
                    lg.set(None);
                    return;
                }
            }
            lg.set(None);
        }
    });
    on_cleanup(move || handle.remove());
}

/// Compute the initial dark/light state (manual `localStorage` override wins
/// over the system `prefers-color-scheme`), sync it into `dark_mode`, and
/// apply the DOM class. Does not itself write to `localStorage` — only an
/// explicit [`toggle_theme`] call persists an override.
#[cfg(feature = "hydrate")]
fn setup_theme(dark_mode: RwSignal<bool>) {
    use leptos::web_sys;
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

/// Sync the `<html>` element's `dark` class with the given state.
#[cfg(feature = "hydrate")]
fn apply_theme_class(dark: bool) {
    use leptos::web_sys;
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let Some(root) = document.document_element() else {
        return;
    };
    let Ok(html) = root.dyn_into::<web_sys::HtmlElement>() else {
        return;
    };
    if dark {
        let _ = html.class_list().add_1("dark");
    } else {
        let _ = html.class_list().remove_1("dark");
    }
}

/// Persist the manual theme override to `localStorage` (Task 4).
#[cfg(feature = "hydrate")]
fn persist_theme(dark: bool) {
    use leptos::web_sys;
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(storage) = window.local_storage().ok().flatten() else {
        return;
    };
    let _ = storage.set_item("ideapot-theme", if dark { "dark" } else { "light" });
}
