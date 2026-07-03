use dioxus::prelude::*;

#[derive(Clone, Copy)]
pub struct Command {
    pub id: &'static str,
    pub shortcut: &'static str,
    pub label: &'static str,
    pub action: Callback<()>,
    pub disabled: Signal<bool>,
}

#[derive(Clone, Copy)]
pub struct CommandRegistry {
    commands: Signal<Vec<Command>>,
}

impl CommandRegistry {
    pub fn new(commands: Signal<Vec<Command>>) -> Self {
        Self { commands }
    }

    pub fn register(mut self, cmd: Command) {
        self.commands.write().push(cmd);
    }

    pub fn deregister(mut self, id: &'static str) {
        self.commands.write().retain(|c| c.id != id);
    }

    pub fn commands(&self) -> Vec<Command> {
        self.commands.read().clone()
    }
}

#[component]
pub fn CommandPalette() -> Element {
    let registry = use_context::<CommandRegistry>();
    let mut chrome = use_context::<crate::routes::ChromeModal>();
    let mut query = use_signal(String::new);
    let mut selected = use_signal(|| 0usize);

    let filtered_commands = move || {
        let q = query().to_lowercase();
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

    let mut close = move || chrome.close_palette();

    #[cfg(feature = "web")]
    {
        use std::cell::RefCell;
        use std::rc::Rc;

        let trigger: Rc<RefCell<Option<web_sys::HtmlElement>>> = Rc::new(RefCell::new(None));
        let mut was_open = use_signal(|| false);
        use_effect(move || {
            let now_open = chrome.is_palette_open();
            if now_open && !*was_open.peek() {
                *trigger.borrow_mut() = capture_active_element();
                focus_palette_dialog();
            } else if !now_open && *was_open.peek() {
                if let Some(el) = trigger.borrow_mut().take() {
                    let _ = el.focus();
                }
            }
            was_open.set(now_open);
        });
    }

    if !chrome.is_palette_open() {
        return rsx! {};
    }

    rsx! {
        // Backdrop — click to dismiss.
        div {
            class: "fixed inset-0 z-40 bg-ink/40",
            aria_hidden: "true",
            onclick: move |_| close(),
        }
        // Dialog.
        div {
            id: "command-palette-dialog",
            role: "dialog",
            aria_modal: "true",
            aria_label: "Command palette",
            class: "fixed inset-0 z-50 flex flex-col overflow-hidden bg-surface-raised md:inset-auto md:left-1/2 md:top-[20%] md:block md:w-[min(560px,90vw)] md:-translate-x-1/2 md:rounded-lg md:border md:border-rule md:shadow-lg",
            onkeydown: move |ev| {
                match ev.key() {
                    Key::Escape => {
                        ev.prevent_default();
                        close();
                    }
                    Key::Tab => {
                        if trap_tab_focus(ev.modifiers().contains(Modifiers::SHIFT)) {
                            ev.prevent_default();
                        }
                    }
                    Key::ArrowDown => {
                        ev.prevent_default();
                        let max = filtered_commands().len();
                        selected.with_mut(|i| if max > 0 { *i = (*i + 1) % max });
                    }
                    Key::ArrowUp => {
                        ev.prevent_default();
                        let max = filtered_commands().len();
                        selected.with_mut(|i| if max > 0 { *i = (*i + max - 1) % max });
                    }
                    Key::Enter => {
                        ev.prevent_default();
                        if let Some(cmd) = filtered_commands().get(selected()) {
                            if !*cmd.disabled.read() {
                                cmd.action.call(());
                                close();
                            }
                        }
                    }
                    Key::Character(ref c) if c == "j" => {
                        ev.prevent_default();
                        let max = filtered_commands().len();
                        selected.with_mut(|i| if max > 0 { *i = (*i + 1) % max });
                    }
                    Key::Character(ref c) if c == "k" => {
                        ev.prevent_default();
                        let max = filtered_commands().len();
                        selected.with_mut(|i| if max > 0 { *i = (*i + max - 1) % max });
                    }
                    _ => {}
                }
            },
            input {
                r#type: "text",
                autocomplete: "off",
                class: "w-full border-b border-rule bg-transparent px-4 py-3 text-ui text-ink outline-none placeholder:text-ink-faint",
                placeholder: "Type a command…",
                value: "{query}",
                oninput: move |ev| {
                    query.set(ev.value());
                    selected.set(0);
                },
            }
            ul { class: "max-h-[320px] flex-1 overflow-auto py-1 md:flex-none",
                for cmd in filtered_commands() {
                    li { key: "{cmd.id}",
                        button {
                            r#type: "button",
                            class: if *cmd.disabled.read() {
                                "flex w-full items-center justify-between px-4 py-2 text-ui text-ink-faint"
                            } else {
                                "flex w-full items-center justify-between px-4 py-2 text-ui text-ink hover:bg-surface-inset"
                            },
                            disabled: *cmd.disabled.read(),
                            onclick: move |_| {
                                if !*cmd.disabled.read() {
                                    cmd.action.call(());
                                    close();
                                }
                            },
                            span { "{cmd.label}" }
                            code { class: "text-ui-meta text-ink-soft",
                                "{cmd.shortcut}"
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(feature = "web")]
fn focus_palette_dialog() {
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

#[cfg(feature = "web")]
fn capture_active_element() -> Option<web_sys::HtmlElement> {
    use wasm_bindgen::JsCast;
    let window = web_sys::window()?;
    let document = window.document()?;
    let active = document.active_element()?;
    active.dyn_into::<web_sys::HtmlElement>().ok()
}

#[cfg(feature = "web")]
fn trap_tab_focus(shift: bool) -> bool {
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

#[cfg(not(feature = "web"))]
fn trap_tab_focus(_shift: bool) -> bool {
    false
}
