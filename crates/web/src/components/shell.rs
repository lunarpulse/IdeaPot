//! Workspace shell — the `/session/:id` surface (refactored in Story 1.7b).
//!
//! Story 1.7a built the 3-view workspace. Story 1.7b extracts the shared
//! header chrome into `AppHeader` (rendered by `AppLayout`), lifts the
//! `CommandRegistry` and command palette to `AppLayout`, and turns the `g h`
//! chord into real route navigation (`navigator().push(Route::Home {})`).
//! This component now renders only workspace content: a density toolbar, the
//! 4-column workspace, mobile sheets, and an aria-live region.
//!
//! Bug fix (Story 1.7b, Task 3 / Dev Note #12): the keyboard listener leaked
//! via `closure.forget()`. Once routing unmounts `Shell`, that leaked listener
//! kept firing against dropped `Signal`s. It is now stored in an
//! `Rc<RefCell<Option<…>>>` and detached via `use_drop` on unmount.

#[cfg(test)]
use std::cell::RefCell;

use dioxus::prelude::*;

use crate::components::command_palette::{Command, CommandRegistry};
use crate::components::consensus_rail::ConsensusRail;
use crate::components::convergence_panel::ConvergencePanel;
use crate::components::dag_view::DagView;
use crate::components::document_view::{CommentSelection, DocumentView, SelectionInfo};
use crate::components::outline_rail::OutlineRail;
use crate::routes::{ChromeModal, Route};

#[cfg(test)]
thread_local! {
    pub(crate) static SHELL_COMMENT_SELECTION: RefCell<Option<CommentSelection>> = const { RefCell::new(None) };
    pub(crate) static SHELL_INITIAL_SELECTION: RefCell<Option<SelectionInfo>> = const { RefCell::new(None) };
}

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

#[derive(Props, PartialEq, Clone)]
pub struct ShellProps {
    #[props(default)]
    pub title: String,
    #[props(default)]
    pub version: u32,
    #[props(default)]
    pub html: String,
    #[props(default)]
    pub anchor_ids: Vec<String>,
    #[props(default)]
    pub artifact_id: String,
}

#[component]
pub fn Shell(props: ShellProps) -> Element {
    let active_view = use_signal(|| ActiveView::Document);
    let mut density = use_signal(|| Density::Clean);
    let mut chrome = use_context::<ChromeModal>();

    // Shared comment-selection state for Story 1.9. Provided here so both the
    // document view (which writes the selection) and the convergence panel /
    // composer (which reads it) can share one source of truth. Captured for
    // tests so the SSR keyflow test can drive the selection signal directly.
    #[cfg(test)]
    let initial_selection = SHELL_INITIAL_SELECTION.with(|s| s.borrow().clone());
    #[cfg(not(test))]
    let initial_selection: Option<SelectionInfo> = None;
    let comment_selection = use_signal(move || initial_selection);
    let focused_anchor = use_signal(|| None::<String>);
    let composer_open = use_signal(|| false);
    let reload_comments = use_signal(|| 0u64);
    let ctx = CommentSelection {
        selection: comment_selection,
        focused_anchor,
        composer_open,
        reload_comments,
    };
    #[cfg(test)]
    SHELL_COMMENT_SELECTION.with(|s| *s.borrow_mut() = Some(ctx));
    use_context_provider(|| ctx);

    // The registry is provided by `AppLayout`. `Shell` only registers the
    // workspace page-local commands and deregisters them on unmount so the
    // palette never shows ghost commands on the session-list home.
    let registry = use_context::<CommandRegistry>();
    let mut comment_disabled = use_signal(|| true);
    register_nav_commands(&registry, active_view);
    register_comment_command(
        &registry,
        comment_selection,
        composer_open,
        comment_disabled,
    );
    use_drop(move || {
        for id in [
            "nav-home",
            "nav-document",
            "nav-dag",
            "nav-inbox",
            "nav-settings",
            "comment-on-selection",
        ] {
            registry.deregister(id);
        }
    });

    use_effect(move || {
        comment_disabled.set(comment_selection.read().is_none());
    });

    #[cfg(feature = "web")]
    setup_shell_keyboard(active_view, chrome, registry);

    // `open_sheet`/`close_sheet` route through the shared `ChromeModal`
    // (Story 1.7b review fix) so opening a sheet always closes the command
    // palette too, and vice versa — mutual exclusion by construction.
    let mut open_sheet = move |panel: SheetPanel| {
        chrome.open_sheet(panel);
    };
    let mut close_sheet = move || chrome.close_sheet();

    rsx! {
        div { class: "flex h-full flex-col",
            // Workspace-local toolbar (density is workspace-specific; shared
            // chrome lives in `AppHeader`).
            div { class: "flex items-center justify-between border-b border-rule px-4 py-1",
                button {
                    r#type: "button",
                    class: "text-ui text-ink-soft hover:text-ink",
                    title: "Toggle workspace density",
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
            }

            // 4-column workspace.
            div { class: "flex flex-1 overflow-hidden",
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

                main {
                    class: "flex-1 overflow-auto p-doc-padding",
                    tabindex: "-1",
                    if active_view() == ActiveView::Document {
                        DocumentView {
                            title: props.title.clone(),
                            version: props.version,
                            html: props.html.clone(),
                            anchor_ids: props.anchor_ids.clone(),
                        }
                    }
                    if active_view() == ActiveView::Dag {
                        DagView {}
                    }
                }

                div { class: "hidden w-[14px] shrink-0 lg:block",
                    ConsensusRail {}
                }

                aside {
                    aria_label: "Convergence",
                    class: "hidden w-[332px] shrink-0 flex-col overflow-auto border-l border-rule lg:flex",
                    ConvergencePanel {
                        artifact_id: props.artifact_id.clone(),
                    }
                }
            }

            // Bottom action bar (mobile only).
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

            // Overlay sheets.
            if chrome.active_sheet() == Some(SheetPanel::Outline) {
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
            if chrome.active_sheet() == Some(SheetPanel::Convergence) {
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
                    ConvergencePanel {
                        artifact_id: props.artifact_id.clone(),
                    }
                }
            }

            // aria-live region.
            div { aria_live: "polite", class: "sr-only" }
        }
    }
}

fn register_nav_commands(registry: &CommandRegistry, mut active_view: Signal<ActiveView>) {
    // Deregister first so re-renders don't accumulate duplicate commands.
    for id in [
        "nav-home",
        "nav-document",
        "nav-dag",
        "nav-inbox",
        "nav-settings",
    ] {
        registry.deregister(id);
    }

    let always_enabled = use_signal(|| false);
    let go_document = Callback::new(move |_| {
        active_view.set(ActiveView::Document);
        focus_active_heading();
    });
    let go_dag = Callback::new(move |_| {
        active_view.set(ActiveView::Dag);
        focus_active_heading();
    });
    // `g h` performs real route navigation to the session-list home. Type-safe:
    // `Route::Home {}` is compiler-checked. `navigator()` is valid here because
    // `Shell` only renders inside the `Router` subtree (via `AppLayout`'s
    // `Outlet`); the callback body runs on click/keypress, never during render.
    let go_home = Callback::new(move |_| {
        navigator().push(Route::Home {});
    });
    let go_inbox = Callback::new(move |_: ()| {});
    let go_settings = Callback::new(move |_: ()| {});

    registry.register(Command {
        id: "nav-home",
        shortcut: "g h",
        label: "Go to Home",
        action: go_home,
        disabled: always_enabled,
    });
    registry.register(Command {
        id: "nav-document",
        shortcut: "g e",
        label: "Go to Document",
        action: go_document,
        disabled: always_enabled,
    });
    registry.register(Command {
        id: "nav-dag",
        shortcut: "g d",
        label: "Go to DAG",
        action: go_dag,
        disabled: always_enabled,
    });
    registry.register(Command {
        id: "nav-inbox",
        shortcut: "g i",
        label: "Go to Inbox",
        action: go_inbox,
        disabled: always_enabled,
    });
    registry.register(Command {
        id: "nav-settings",
        shortcut: "g ,",
        label: "Go to Settings",
        action: go_settings,
        disabled: always_enabled,
    });
}

fn register_comment_command(
    registry: &CommandRegistry,
    selection: Signal<Option<SelectionInfo>>,
    mut composer_open: Signal<bool>,
    disabled: Signal<bool>,
) {
    // Deregister first so re-renders don't accumulate duplicate commands.
    registry.deregister("comment-on-selection");

    let action = Callback::new(move |_| {
        if selection.read().is_some() {
            composer_open.set(true);
        }
    });

    registry.register(Command {
        id: "comment-on-selection",
        shortcut: "c",
        label: "Comment on selection",
        action,
        disabled,
    });
}

#[cfg(feature = "web")]
fn focus_active_heading() {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    if let Ok(Some(heading)) =
        document.query_selector("main h1[tabindex=\"-1\"], main h2[tabindex=\"-1\"]")
    {
        if let Ok(el) = heading.dyn_into::<web_sys::HtmlElement>() {
            let _ = el.focus();
        }
    }
}

#[cfg(not(feature = "web"))]
fn focus_active_heading() {}

#[cfg(feature = "web")]
fn focus_is_in_text_input() -> bool {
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

/// Register `Shell`'s page-local keyboard chords: the `g`-prefix view switches
/// (`g h` → home, `g e` → document, `g d` → DAG) and `Escape` to close any
/// open overlay sheet. Global chords (`⌘K`, palette `Escape`) live on
/// `AppLayout`.
///
/// The `Closure` + `Window` are stored in an `Rc<RefCell<Option<…>>>` so a
/// `use_drop` hook detaches the listener when `Shell` unmounts (route change).
/// We never `.forget()` — a leaked listener firing against dropped `Signal`s
/// was the bug fixed by this story.
#[cfg(feature = "web")]
fn setup_shell_keyboard(
    mut active_view: Signal<ActiveView>,
    mut chrome: ChromeModal,
    registry: CommandRegistry,
) {
    use std::cell::Cell;
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;

    let last_g: Rc<Cell<Option<f64>>> = Rc::new(Cell::new(None));

    type ListenerHandle =
        Rc<RefCell<Option<(Closure<dyn FnMut(web_sys::KeyboardEvent)>, web_sys::Window)>>>;
    let stored: ListenerHandle = Rc::new(RefCell::new(None));

    let closure = Closure::wrap(Box::new({
        let lg = last_g.clone();
        move |ev: web_sys::KeyboardEvent| {
            let key = ev.key();

            if key == "Escape" {
                chrome.close_sheet();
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
            if key == "c" && !ev.meta_key() && !ev.ctrl_key() && !ev.alt_key() {
                if let Some(cmd) = registry
                    .commands()
                    .into_iter()
                    .find(|c| c.id == "comment-on-selection")
                {
                    if !*cmd.disabled.read() {
                        cmd.action.call(());
                        lg.set(None);
                        return;
                    }
                }
            }
            if let Some(t) = lg.get() {
                if now - t < 500.0 {
                    let matched = match key.as_str() {
                        "h" => {
                            navigator().push(Route::Home {});
                            chrome.close_sheet();
                            true
                        }
                        "e" => {
                            active_view.set(ActiveView::Document);
                            chrome.close_sheet();
                            focus_active_heading();
                            true
                        }
                        "d" => {
                            active_view.set(ActiveView::Dag);
                            chrome.close_sheet();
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

    let Some(window) = web_sys::window() else {
        return;
    };
    let _ = window.add_event_listener_with_callback("keydown", closure.as_ref().unchecked_ref());

    *stored.borrow_mut() = Some((closure, window.clone()));

    use_drop({
        let stored = stored.clone();
        move || {
            if let Some((closure, window)) = stored.borrow_mut().take() {
                let _ = window.remove_event_listener_with_callback(
                    "keydown",
                    closure.as_ref().unchecked_ref(),
                );
            }
        }
    });
}
