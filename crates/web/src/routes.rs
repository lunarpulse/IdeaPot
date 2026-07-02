//! Application routing (Story 1.7b).
//!
//! The session-list home is the entry surface (UX-DR23: "enter a session,
//! never single-session-direct"). `/` renders the session list; entering a
//! session navigates to `/session/:id`, which renders the existing workspace
//! `Shell`. Both routes share chrome (branding, theme toggle, `⌘K` trigger,
//! command palette) via the `AppLayout` layout component.
//!
//! `AppLayout` owns the cross-page invariants:
//! - `CommandRegistry` (provided via context, consumed by `Shell` and
//!   `CommandPalette`),
//! - `ChromeModal` (provided via context) — the single source of truth for
//!   the command-palette open state AND the active workspace overlay sheet.
//!   The two are mutually exclusive by construction: opening one always
//!   closes the other, so no page has to remember to close a sibling
//!   overlay (review fix, Story 1.7b: lifting `palette_open` out of `Shell`
//!   silently dropped the old `palette_open.set(false)` guard in
//!   `open_sheet`, letting a mobile sheet and the palette coexist),
//! - the theme state (`dark_mode`),
//! - global keyboard chords (`⌘K`, `Escape`) that must work on every page.
//!
//! Page-local concerns stay on their pages: `Shell` keeps the `g e` / `g d`
//! view-switching chords and the density toggle; `SessionListHome` is pure
//! session-list content.

use dioxus::prelude::*;

use crate::components::app_header::AppHeader;
use crate::components::command_palette::{CommandPalette, CommandRegistry};
use crate::components::session_list_home::SessionListHome;
use crate::components::shell::{Shell, SheetPanel};

#[derive(Routable, Clone, PartialEq)]
pub enum Route {
    #[layout(AppLayout)]
    #[route("/")]
    Home {},
    #[route("/session/:id")]
    Session { id: String },
}

/// Shared chrome rendered around every route. `AppHeader` (branding, theme
/// toggle, `⌘K` trigger) and `CommandPalette` live here so every page gets
/// them automatically via the `Outlet`. Workspace-specific controls (density
/// toggle) are NOT here — they stay in `Shell`.
#[component]
fn AppLayout() -> Element {
    let commands = use_signal(Vec::<_>::new);
    let registry = CommandRegistry::new(commands);
    use_context_provider(|| registry);

    let palette_open = use_signal(|| false);
    let sheet_open = use_signal(|| None::<SheetPanel>);
    let chrome_modal = ChromeModal::new(palette_open, sheet_open);
    use_context_provider(|| chrome_modal);

    let dark_mode = use_signal(|| false);

    // Review fix (Story 1.7b): `use_hook` runs its closure exactly once, on
    // this component's first render. Calling `setup_app_keyboard`/
    // `setup_theme` unconditionally in the render body (as originally
    // written) re-ran on every re-render `AppLayout` had — e.g. every ⌘K
    // toggle, since it reads `chrome_modal`'s `palette_open` — adding a
    // brand-new `keydown` listener each time. Only the first render's
    // listener was ever detached by `use_drop` (Dioxus only runs a given
    // `use_hook` slot's initializer once), so every subsequent listener
    // leaked and kept firing. Wrapping the setup in `use_hook` registers it
    // exactly once per `AppLayout` lifetime.
    #[cfg(feature = "web")]
    use_hook(|| {
        setup_app_keyboard(chrome_modal);
        crate::components::app_header::setup_theme(dark_mode);
    });

    rsx! {
        div { class: "flex h-screen flex-col bg-surface-page font-ui text-ink",
            AppHeader { dark_mode }
            div { class: "flex flex-1 flex-col overflow-hidden",
                Outlet::<Route> {}
            }
            CommandPalette {}
        }
    }
}

/// Single source of truth for chrome-level overlay state, owned by
/// `AppLayout` and provided via context. The command palette and any
/// page-local overlay sheet share one modal "slot": opening either always
/// closes the other. This replaces the pre-refactor pattern where `Shell`
/// closed the palette directly (`palette_open.set(false)`) before opening a
/// sheet — that guard silently broke when `palette_open` moved up to
/// `AppLayout`, since `Shell` no longer had a signal to reach. Routing the
/// mutation through one shared type means the next page that adds an
/// overlay (Epic 3, Epic 8, …) gets the exclusion for free.
#[derive(Clone, Copy)]
pub(crate) struct ChromeModal {
    palette_open: Signal<bool>,
    sheet_open: Signal<Option<SheetPanel>>,
}

impl ChromeModal {
    pub(crate) fn new(palette_open: Signal<bool>, sheet_open: Signal<Option<SheetPanel>>) -> Self {
        Self { palette_open, sheet_open }
    }

    pub(crate) fn is_palette_open(&self) -> bool {
        *self.palette_open.read()
    }

    pub(crate) fn open_palette(&mut self) {
        self.sheet_open.set(None);
        self.palette_open.set(true);
    }

    pub(crate) fn close_palette(&mut self) {
        self.palette_open.set(false);
    }

    #[cfg(feature = "web")]
    fn toggle_palette(&mut self) {
        if *self.palette_open.peek() {
            self.close_palette();
        } else {
            self.open_palette();
        }
    }

    pub(crate) fn active_sheet(&self) -> Option<SheetPanel> {
        *self.sheet_open.read()
    }

    pub(crate) fn open_sheet(&mut self, panel: SheetPanel) {
        self.palette_open.set(false);
        self.sheet_open.set(Some(panel));
    }

    pub(crate) fn close_sheet(&mut self) {
        self.sheet_open.set(None);
    }
}

/// Route component for `Home {}` — renders the session-list home page (the
/// app entry surface). The `Routable` macro resolves the `Home` variant to
/// this component by name.
#[component]
fn Home() -> Element {
    rsx! { SessionListHome {} }
}
/// Wraps `Shell` for the `/session/:id` route. The session id is accepted for
/// type-safe route matching but not yet wired to any domain model — `Shell`
/// renders placeholder workspace content regardless. Real session data
/// arrives with Story 1.8 (artifact import).
#[component]
fn Session(id: String) -> Element {
    let _ = id;
    rsx! { Shell {} }
}

/// Global keyboard chords that must fire on every page: `⌘K` / `Ctrl-K`
/// toggles the command palette; `Escape` dismisses it. Page-local chords
/// (`g e`, `g d`, …) are registered by the page itself.
///
/// The `Closure` and `Window` are stored in an `Rc<RefCell<Option<…>>>` so a
/// `use_drop` hook can detach the listener when `AppLayout` unmounts. We never
/// call `.forget()` — a leaked listener would outlive the `Signal`s it closes
/// over and fire against dropped state (the bug fixed in Story 1.7b for
/// `Shell`'s listener; the same discipline applies here).
#[cfg(feature = "web")]
fn setup_app_keyboard(mut chrome: ChromeModal) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;

    type ListenerHandle =
        Rc<RefCell<Option<(Closure<dyn FnMut(web_sys::KeyboardEvent)>, web_sys::Window)>>>;
    let stored: ListenerHandle = Rc::new(RefCell::new(None));

    let closure = Closure::wrap(Box::new(move |ev: web_sys::KeyboardEvent| {
        let key = ev.key();
        if (ev.meta_key() || ev.ctrl_key()) && key == "k" {
            ev.prevent_default();
            chrome.toggle_palette();
            return;
        }
        if key == "Escape" {
            chrome.close_palette();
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
