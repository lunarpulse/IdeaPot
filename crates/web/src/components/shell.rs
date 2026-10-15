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
#[cfg(any(feature = "web", test))]
use ideapot_kernel::Uuid;
#[cfg(feature = "web")]
use ideapot_wire::EphemeralFrame;
#[cfg(any(feature = "web", test))]
use ideapot_wire::SseFrame;

use crate::components::command_palette::{Command, CommandRegistry};
use crate::components::consensus_rail::ConsensusRail;
use crate::components::convergence_panel::ConvergencePanel;
use crate::components::dag_view::DagView;
use crate::components::document_view::{CommentSelection, DocumentView, SelectionInfo};
use crate::components::outline_rail::OutlineRail;
#[cfg(feature = "web")]
use crate::components::presence_chip::{
    conflict_announcement_priority, upsert_client_presence, AnnouncementPriority,
};
use crate::components::presence_chip::{ClientPresence, PresenceAnnouncements, PresenceRail};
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
    let initial_realtime_artifact_id = props.artifact_id.clone();
    let mut realtime_artifact_id = use_signal(move || initial_realtime_artifact_id);
    let presence_entries = use_signal(Vec::<ClientPresence>::new);
    let presence_now = use_signal(client_now_millis);
    let presence_stream_stale = use_signal(|| false);
    #[cfg(feature = "web")]
    let pending_polite_presence_announcement = use_signal(String::new);
    let polite_presence_announcement = use_signal(String::new);
    let assertive_presence_announcement = use_signal(String::new);
    let ctx = CommentSelection {
        selection: comment_selection,
        focused_anchor,
        composer_open,
        reload_comments,
    };
    #[cfg(test)]
    SHELL_COMMENT_SELECTION.with(|s| *s.borrow_mut() = Some(ctx));
    use_context_provider(|| ctx);

    let effect_artifact_id = props.artifact_id.clone();
    use_effect(move || {
        if *realtime_artifact_id.read() != effect_artifact_id {
            realtime_artifact_id.set(effect_artifact_id.clone());
        }
    });
    #[cfg(feature = "web")]
    use_hook({
        let realtime_artifact_id = realtime_artifact_id;
        let reload_comments = ctx.reload_comments;
        move || {
            setup_realtime_reload(
                realtime_artifact_id,
                reload_comments,
                presence_entries,
                presence_stream_stale,
                pending_polite_presence_announcement,
                assertive_presence_announcement,
            )
        }
    });
    #[cfg(feature = "web")]
    use_hook(move || {
        setup_presence_tick(
            presence_now,
            pending_polite_presence_announcement,
            polite_presence_announcement,
        )
    });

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
                PresenceRail {
                    entries: presence_entries(),
                    now_millis: presence_now(),
                    stream_stale: presence_stream_stale(),
                }
                span { class: "text-ui-meta text-ink-faint", title: "Notifications (placeholder)",
                    "○"
                }
            }
            PresenceAnnouncements {
                polite: polite_presence_announcement(),
                assertive: assertive_presence_announcement(),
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

#[cfg(any(feature = "web", test))]
fn is_current_comment_update(artifact_id: &str, frame: &SseFrame) -> bool {
    let Ok(artifact_id) = Uuid::parse_str(artifact_id) else {
        return false;
    };
    let SseFrame::Durable(durable) = frame else {
        return false;
    };
    durable.event.stream_id == Uuid::new_v5(&artifact_id, b"comments")
}

/// The action the realtime client takes when the native `EventSource` fires
/// its `error` event.
#[cfg(any(feature = "web", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RealtimeRecovery {
    /// Transient: the `EventSource` is reconnecting on its own (readyState
    /// CONNECTING/OPEN). Its retained `Last-Event-ID` is still trustworthy, so
    /// leave the cursor to the browser's native resume.
    AwaitReconnect,
    /// Terminal: the stream entered CLOSED — e.g. a stale `Last-Event-ID`
    /// answered with HTTP 204. The dead cursor must be discarded: reset local
    /// state and open a fresh subscription with no `Last-Event-ID`.
    Reset,
}

/// Native `EventSource` readyState value that signals the terminal CLOSED
/// state (CONNECTING = 0, OPEN = 1, CLOSED = 2).
#[cfg(any(feature = "web", test))]
const EVENT_SOURCE_READY_STATE_CLOSED: u16 = 2;

/// Classify an `EventSource` `error` by its current `readyState`. Only CLOSED
/// is terminal; everything else is a transient reconnect whose cursor is safe.
#[cfg(any(feature = "web", test))]
fn classify_realtime_recovery(ready_state: u16) -> RealtimeRecovery {
    if ready_state == EVENT_SOURCE_READY_STATE_CLOSED {
        RealtimeRecovery::Reset
    } else {
        RealtimeRecovery::AwaitReconnect
    }
}

/// Reconnect is delegated to the browser's `EventSource`: it retains the last
/// SSE `id` and sends `Last-Event-ID` on reconnect. The listener reacts only to
/// durable events for this workspace's comment stream.
#[cfg(feature = "web")]
fn setup_realtime_reload(
    artifact_id: Signal<String>,
    mut reload_comments: Signal<u64>,
    mut presence_entries: Signal<Vec<ClientPresence>>,
    mut presence_stream_stale: Signal<bool>,
    mut polite_announcement: Signal<String>,
    mut assertive_announcement: Signal<String>,
) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;

    let Ok(event_source) = web_sys::EventSource::new("/api/events") else {
        return;
    };
    let listener: Closure<dyn FnMut(web_sys::MessageEvent)> =
        Closure::wrap(Box::new(move |event: web_sys::MessageEvent| {
            let Some(payload) = event.data().as_string() else {
                return;
            };
            let Ok(frame) = serde_json::from_str::<SseFrame>(&payload) else {
                return;
            };
            presence_stream_stale.set(false);
            match frame.clone() {
                SseFrame::Ephemeral(EphemeralFrame::Presence(presence)) => {
                    let actor_name = presence.actor_name.clone();
                    let leaving = presence.state == ideapot_wire::PresenceStateWire::StaleGone;
                    let mut priority = None;
                    presence_entries.with_mut(|entries| {
                        priority = upsert_client_presence(entries, presence, client_now_millis());
                    });
                    if priority == Some(AnnouncementPriority::Polite) {
                        let message = if leaving {
                            format!("{actor_name} left")
                        } else {
                            format!("{actor_name} joined")
                        };
                        polite_announcement.set(message);
                    }
                }
                SseFrame::Ephemeral(EphemeralFrame::ConflictNotice(_)) => {
                    if conflict_announcement_priority() == AnnouncementPriority::Assertive {
                        assertive_announcement.set("Editing conflict detected".to_owned());
                    }
                }
                _ => {}
            }
            let current_artifact_id = artifact_id.read().clone();
            if is_current_comment_update(&current_artifact_id, &frame) {
                reload_comments.set(reload_comments.read_unchecked().wrapping_add(1));
            }
        }) as Box<dyn FnMut(_)>);
    if event_source
        .add_event_listener_with_callback("message", listener.as_ref().unchecked_ref())
        .is_err()
    {
        event_source.close();
        return;
    }

    type ListenerHandle = Rc<
        RefCell<
            Option<(
                Closure<dyn FnMut(web_sys::MessageEvent)>,
                Closure<dyn FnMut(web_sys::Event)>,
                web_sys::EventSource,
            )>,
        >,
    >;
    let stored: ListenerHandle = Rc::new(RefCell::new(None));

    // The native EventSource fires `error` on any transport failure. Only the
    // terminal CLOSED readyState (e.g. a stale Last-Event-ID answered with HTTP
    // 204) warrants a reset: CONNECTING/OPEN are transient reconnects whose
    // retained Last-Event-ID is safe, so we leave them to the browser.
    let error_listener: Closure<dyn FnMut(web_sys::Event)> = Closure::wrap(Box::new({
        let stored = stored.clone();
        move |_event: web_sys::Event| {
            presence_stream_stale.set(true);
            let need_reset = stored
                .borrow()
                .as_ref()
                .map_or(false, |(_, _, event_source)| {
                    classify_realtime_recovery(event_source.ready_state())
                        == RealtimeRecovery::Reset
                });
            if !need_reset {
                return;
            }
            // Fail closed: stop the dead stream, then reload the page so a
            // fresh subscription opens with no Last-Event-ID — the client
            // reconverges from store truth instead of silently clamping its
            // cursor onto a stale feed.
            if let Some((_, _, dead)) = stored.borrow_mut().take() {
                dead.close();
            }
            if let Some(window) = web_sys::window() {
                let _ = window.location().reload();
            }
        }
    })
        as Box<dyn FnMut(_)>);
    if event_source
        .add_event_listener_with_callback("error", error_listener.as_ref().unchecked_ref())
        .is_err()
    {
        let _ = event_source
            .remove_event_listener_with_callback("message", listener.as_ref().unchecked_ref());
        event_source.close();
        return;
    }

    *stored.borrow_mut() = Some((listener, error_listener, event_source));
    use_drop({
        let stored = stored.clone();
        move || {
            if let Some((message, error, event_source)) = stored.borrow_mut().take() {
                let _ = event_source.remove_event_listener_with_callback(
                    "message",
                    message.as_ref().unchecked_ref(),
                );
                let _ = event_source
                    .remove_event_listener_with_callback("error", error.as_ref().unchecked_ref());
                event_source.close();
            }
        }
    });
}

#[cfg(feature = "web")]
fn client_now_millis() -> i64 {
    js_sys::Date::now() as i64
}

#[cfg(not(feature = "web"))]
fn client_now_millis() -> i64 {
    0
}

#[cfg(feature = "web")]
fn setup_presence_tick(
    mut now_millis: Signal<i64>,
    mut pending_polite_announcement: Signal<String>,
    mut polite_announcement: Signal<String>,
) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::prelude::*;

    let Some(window) = web_sys::window() else {
        return;
    };
    now_millis.set(client_now_millis());
    let tick: Closure<dyn FnMut()> = Closure::wrap(Box::new(move || {
        now_millis.set(client_now_millis());
        let pending = pending_polite_announcement.read().clone();
        if !pending.is_empty() {
            polite_announcement.set(pending);
            pending_polite_announcement.set(String::new());
        }
    }));
    let Ok(interval_id) = window.set_interval_with_callback_and_timeout_and_arguments_0(
        tick.as_ref().unchecked_ref(),
        1_000,
    ) else {
        return;
    };
    let timer = Rc::new(RefCell::new(Some((interval_id, tick, window))));
    use_drop({
        let timer = timer.clone();
        move || {
            if let Some((interval_id, _tick, window)) = timer.borrow_mut().take() {
                window.clear_interval_with_handle(interval_id);
            }
        }
    });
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

#[cfg(test)]
mod realtime_tests {
    use super::{classify_realtime_recovery, is_current_comment_update, RealtimeRecovery};
    use ideapot_kernel::Uuid;
    use ideapot_wire::{
        ActorKindWire, ActorWire, DurableFrame, EphemeralFrame, PresenceStateWire, PresenceWire,
        RecordedEventWire, SseFrame, WIRE_SCHEMA_VERSION,
    };

    fn durable(stream_id: Uuid) -> SseFrame {
        SseFrame::Durable(DurableFrame::new(
            7,
            RecordedEventWire {
                event_id: 71,
                stream_id,
                schema_version: WIRE_SCHEMA_VERSION,
                actor: ActorWire {
                    kind: ActorKindWire::Human,
                    id: "realtime-test".to_owned(),
                },
                recorded_at: 7,
                kind: "CommentAdded".to_owned(),
                payload: Default::default(),
                provenance_causation: None,
                cost: None,
                source_capability: None,
            },
        ))
    }

    #[test]
    fn durable_events_reload_only_the_current_comment_stream() {
        let artifact_id = Uuid::from_u128(401);
        let comment_stream_id = Uuid::new_v5(&artifact_id, b"comments");
        let other_stream_id = Uuid::from_u128(402);
        let ephemeral = SseFrame::Ephemeral(EphemeralFrame::Presence(PresenceWire {
            actor: ActorWire {
                kind: ActorKindWire::Human,
                id: "realtime-test".to_owned(),
            },
            actor_name: "Realtime Test".to_owned(),
            state: PresenceStateWire::Viewing,
            region_id: None,
        }));

        assert!(is_current_comment_update(
            &artifact_id.to_string(),
            &durable(comment_stream_id)
        ));
        assert!(!is_current_comment_update(
            &artifact_id.to_string(),
            &durable(other_stream_id)
        ));
        assert!(!is_current_comment_update(
            &artifact_id.to_string(),
            &ephemeral
        ));
        assert!(!is_current_comment_update(
            "not-a-uuid",
            &durable(comment_stream_id)
        ));
    }

    #[test]
    fn only_closed_ready_state_is_terminal() {
        // CONNECTING (0) and OPEN (1) are transient — the native EventSource
        // reconnects on its own, retaining its Last-Event-ID.
        assert_eq!(
            classify_realtime_recovery(0),
            RealtimeRecovery::AwaitReconnect
        );
        assert_eq!(
            classify_realtime_recovery(1),
            RealtimeRecovery::AwaitReconnect
        );
        // CLOSED (2) is terminal — a stale cursor / HTTP 204 killed the stream
        // and the client must reset rather than silently clamp its cursor.
        assert_eq!(classify_realtime_recovery(2), RealtimeRecovery::Reset);
    }
}
