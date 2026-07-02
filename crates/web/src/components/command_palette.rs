//! Command palette skeleton + CommandRegistry (Story 1.7a, AC2).
//!
//! The palette is the keyboard center of gravity: ⌘K opens it, every registered
//! action is discoverable and executable from here. Components register commands
//! via Leptos context; the palette renders them with fuzzy filtering.
//!
//! Definition-of-Done rule (UX-DR27): each later primary-action story registers
//! its shortcut + palette entry. This skeleton registers the initial navigation
//! chords (`g h` / `g e` / `g d` / `g i` / `g ,`); see `shell::register_nav_commands`.

use leptos::prelude::*;

/// A single registered command. Stored in the registry; rendered by the palette.
#[derive(Clone, Copy)]
pub struct Command {
    /// Stable identifier (used as the `<For>` key).
    pub id: &'static str,
    /// Human-facing shortcut, e.g. `"g e"`.
    pub shortcut: &'static str,
    /// Human-facing label, e.g. `"Go to Document"`.
    pub label: &'static str,
    /// Zero-arg action invoked when the command is selected.
    pub action: Callback<()>,
}

/// Shared registry of commands, provided via Leptos context.
///
/// Any component can `register` (and deregister via `on_cleanup`); the palette
/// reads the signal reactively. See Dev Notes → CommandRegistry pattern.
#[derive(Clone, Copy)]
pub struct CommandRegistry {
    commands: RwSignal<Vec<Command>>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self {
            commands: RwSignal::new(Vec::new()),
        }
    }

    pub fn register(&self, cmd: Command) {
        self.commands.update(|cmds| cmds.push(cmd));
    }

    /// Remove a previously registered command by id. Components call this from
    /// `on_cleanup` on unmount so the palette never lists stale actions.
    pub fn deregister(&self, id: &'static str) {
        self.commands.update(|cmds| cmds.retain(|c| c.id != id));
    }

    pub fn commands(&self) -> Vec<Command> {
        self.commands.get()
    }
}

impl Default for CommandRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// The command palette overlay.
///
/// Opens on `⌘K` / `Ctrl+K` (global listener in the shell), closes on `Esc`.
/// `role="dialog"` + `aria-modal="true"`; focus is trapped while open and
/// restored to the trigger element on close (hydrate) — the element that had
/// focus when the palette opened is captured and refocused on close, so this
/// works regardless of what opened it (⌘K, the header button, …).
/// `open` is a shared signal so the shell's keyboard listener can toggle it.
#[component]
pub fn CommandPalette(open: RwSignal<bool>) -> impl IntoView {
    let registry = use_context::<CommandRegistry>().unwrap_or_default();
    let query = RwSignal::new(String::new());
    let selected = RwSignal::new(0usize);

    // Fuzzy filter over the registered commands. A plain reactive closure (reads
    // `query` + `registry`) — `Memo` would require `Command: PartialEq`, which
    // the `Callback` field cannot satisfy; the closure recompute is negligible.
    let filtered_commands = move || {
        let q = query.get().to_lowercase();
        registry
            .commands()
            .into_iter()
            .filter(|c| {
                q.is_empty()
                    || c.label.to_lowercase().contains(&q)
                    || c.shortcut.to_lowercase().contains(&q)
            })
            .collect::<Vec<_>>()
    };

    let close = move || open.set(false);

    #[cfg(feature = "hydrate")]
    {
        use leptos::web_sys;
        use std::cell::RefCell;
        use std::rc::Rc;

        // Capture whatever had focus right before the palette opened, so it can
        // be restored on close (UX-DR31: "restore focus to their trigger").
        let open_for_effect = open;
        let trigger: Rc<RefCell<Option<web_sys::HtmlElement>>> = Rc::new(RefCell::new(None));
        let was_open = RwSignal::new(false);
        Effect::new(move |_| {
            let now_open = open_for_effect.get();
            if now_open && !was_open.get_untracked() {
                *trigger.borrow_mut() = capture_active_element();
                focus_palette_dialog();
            } else if !now_open && was_open.get_untracked() {
                if let Some(el) = trigger.borrow_mut().take() {
                    let _ = el.focus();
                }
            }
            was_open.set(now_open);
        });
    }

    let on_dialog_keydown = move |ev: leptos::web_sys::KeyboardEvent| {
        let key = ev.key();
        match key.as_str() {
            "Escape" => {
                ev.prevent_default();
                close();
            }
            "Tab" => {
                if trap_tab_focus(ev.shift_key()) {
                    ev.prevent_default();
                }
            }
            "ArrowDown" | "j" => {
                ev.prevent_default();
                let max = filtered_commands().len();
                selected.update(|i| {
                    if max > 0 {
                        *i = (*i + 1) % max;
                    }
                });
            }
            "ArrowUp" | "k" => {
                ev.prevent_default();
                let max = filtered_commands().len();
                selected.update(|i| {
                    if max > 0 {
                        *i = (*i + max - 1) % max;
                    }
                });
            }
            "Enter" => {
                ev.prevent_default();
                if let Some(cmd) = filtered_commands().get(selected.get()) {
                    cmd.action.run(());
                    close();
                }
            }
            _ => {}
        }
    };

    view! {
        <Show when=move || open.get()>
            // Backdrop — click to dismiss.
            <div
                class="fixed inset-0 z-40 bg-ink/40"
                aria-hidden="true"
                on:click=move |_| close()
            ></div>
            // Dialog. Full-screen on mobile (< md); centered modal from md up.
            <div
                id="command-palette-dialog"
                role="dialog"
                aria-modal="true"
                aria-label="Command palette"
                class="fixed inset-0 z-50 flex flex-col overflow-hidden bg-surface-raised md:inset-auto md:left-1/2 md:top-[20%] md:block md:w-[min(560px,90vw)] md:-translate-x-1/2 md:rounded-lg md:border md:border-rule md:shadow-lg"
                on:keydown=on_dialog_keydown
            >
                <input
                    type="text"
                    autocomplete="off"
                    class="w-full border-b border-rule bg-transparent px-4 py-3 text-ui text-ink outline-none placeholder:text-ink-faint"
                    placeholder="Type a command…"
                    prop:value=move || query.get()
                    on:input=move |ev| {
                        query.set(event_target_value(&ev));
                        selected.set(0);
                    }
                />
                <ul class="max-h-[320px] flex-1 overflow-auto py-1 md:flex-none">
                    <For each=move || filtered_commands() key=|cmd| cmd.id let:cmd>
                        <li>
                            <button
                                type="button"
                                class="flex w-full items-center justify-between px-4 py-2 text-ui text-ink hover:bg-surface-inset"
                                on:click=move |_| {
                                    cmd.action.run(());
                                    close();
                                }
                            >
                                <span>{cmd.label}</span>
                                <code class="text-ui-meta text-ink-soft">
                                    {cmd.shortcut}
                                </code>
                            </button>
                        </li>
                    </For>
                </ul>
            </div>
        </Show>
    }
}

/// Focus the palette's search input (hydrate only).
#[cfg(feature = "hydrate")]
fn focus_palette_dialog() {
    use leptos::web_sys;
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    if let Ok(Some(input)) = document.query_selector("#command-palette-dialog input") {
        if let Ok(el) = input.dyn_into::<web_sys::HtmlElement>() {
            let _ = el.focus();
        }
    }
}

/// Snapshot the currently focused element, to be refocused when the palette
/// closes (hydrate only).
#[cfg(feature = "hydrate")]
fn capture_active_element() -> Option<leptos::web_sys::HtmlElement> {
    use leptos::web_sys;
    use wasm_bindgen::JsCast;
    let window = web_sys::window()?;
    let document = window.document()?;
    let active = document.active_element()?;
    active.dyn_into::<web_sys::HtmlElement>().ok()
}

/// Keep `Tab`/`Shift+Tab` inside the open dialog: wrap from the last focusable
/// element back to the first (and vice versa for `Shift+Tab`). Returns `true`
/// when it wrapped focus (caller should `prevent_default()`).
#[cfg(feature = "hydrate")]
fn trap_tab_focus(shift: bool) -> bool {
    use leptos::web_sys;
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        return false;
    };
    let Some(document) = window.document() else {
        return false;
    };
    let Ok(Some(dialog)) = document.query_selector("#command-palette-dialog") else {
        return false;
    };
    let Ok(list) = dialog.query_selector_all(
        "a[href], button:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex=\"-1\"])",
    ) else {
        return false;
    };
    let len = list.length();
    if len == 0 {
        return false;
    }
    let Some(first) = list
        .get(0)
        .and_then(|n| n.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return false;
    };
    let Some(last) = list
        .get(len - 1)
        .and_then(|n| n.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return false;
    };
    let Some(active) = document.active_element() else {
        return false;
    };
    if shift {
        if active.is_same_node(Some(&first)) {
            let _ = last.focus();
            return true;
        }
    } else if active.is_same_node(Some(&last)) {
        let _ = first.focus();
        return true;
    }
    false
}

#[cfg(not(feature = "hydrate"))]
fn trap_tab_focus(_shift: bool) -> bool {
    false
}
