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
use crate::components::shell::{SheetPanel, Shell};

#[cfg(feature = "server")]
use crate::app_state::app_state;
#[cfg(feature = "server")]
use ideapot_application::{
    ports::acquisition::AcquisitionRequest,
    projections::comment::CommentProjection,
    projections::ProjectionFold,
    services::artifact_handler::{handle_import_artifact, ArtifactCommandInput},
    services::comment_handler::{handle_anchor_comment, CommentCommandInput},
    ArtifactSummary, ContentProvenance, DomainEvent, RenderInput, SourceKind, Span,
    TextPositionSelector, TextQuoteSelector,
};
#[cfg(feature = "server")]
use ideapot_kernel::Uuid;

/// Server-rendered artifact payload delivered to the `Session` route.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct RenderedArtifact {
    pub html: String,
    pub title: String,
    pub version: u32,
    pub anchor_ids: Vec<String>,
}

/// Result returned by the import server function.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct ImportResult {
    pub artifact_id: String,
}

/// Text-quote portion of a comment anchor (client/server serde payload).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct TextQuotePayload {
    pub exact: String,
    pub prefix: String,
    pub suffix: String,
}

/// Text-position portion of a comment anchor (client/server serde payload).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct TextPositionPayload {
    pub start: u32,
    pub end: u32,
}

/// One rendered comment for the Convergence Panel (client/server serde payload).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct CommentPayload {
    pub comment_id: String,
    pub author_id: String,
    pub body_html: String,
    pub anchor_id: String,
    pub text_quote: TextQuotePayload,
    pub text_position: TextPositionPayload,
    pub parent_id: Option<String>,
    pub recorded_at: i64,
}

/// Load and render an artifact from the ledger.
#[server]
pub async fn load_artifact(artifact_id: String) -> Result<RenderedArtifact, ServerFnError> {
    let state = app_state();
    let stream_id = Uuid::parse_str(&artifact_id)
        .map_err(|e| ServerFnError::new(format!("invalid artifact id: {e}")))?;

    let events = state
        .ledger_reader
        .load_events(stream_id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    let summary = ArtifactSummary::fold(stream_id, &events);

    let (markdown_body, span_anchors) = events
        .iter()
        .rev()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::ArtifactImported(evt) => {
                Some((evt.markdown_body.clone(), evt.span_anchors.clone()))
            }
            DomainEvent::ArtifactVersionCreated(evt) => {
                Some((evt.markdown_body.clone(), evt.span_anchors.clone()))
            }
            _ => None,
        })
        .ok_or_else(|| ServerFnError::new("artifact not found"))?;

    let rendered = state
        .renderer
        .render(RenderInput {
            markdown: markdown_body,
            provenance: ContentProvenance::Human,
        })
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    let anchor_ids: Vec<String> = span_anchors
        .iter()
        .map(|anchor| anchor.anchor_id.clone())
        .collect();
    let html_with_anchors = inject_anchor_ids(&rendered.html, &anchor_ids);

    Ok(RenderedArtifact {
        html: html_with_anchors,
        title: summary.title.unwrap_or_else(|| "Untitled".to_owned()),
        version: summary.current_version.max(1),
        anchor_ids,
    })
}

/// Import a BMAD artifact from a local file path and return the artifact id.
#[server]
pub async fn import_artifact(file_path: String) -> Result<ImportResult, ServerFnError> {
    let state = app_state();
    let principal = state
        .identity
        .current_principal()
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;
    let stream_id = state.id_port.next_uuid();
    let artifact_id = stream_id;
    let command_id = state.id_port.next_uuid();
    let event_id_start = state.id_port.next_event_id();
    let recorded_at = state.clock_port.now_millis();

    let result = handle_import_artifact(
        state.ledger_writer.as_ref(),
        state.ledger_reader.as_ref(),
        state.acquisition.as_ref(),
        ArtifactCommandInput {
            stream_id,
            command_id,
            artifact_id,
            actor: principal.actor,
            event_id_start,
            recorded_at,
            source: AcquisitionRequest {
                source_kind: SourceKind::LocalFile,
                uri: file_path,
            },
        },
    )
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    // Ring the durable doorbell for every committed global sequence number so
    // connected subscribers reconcile the new artifact from store truth. The
    // `.map_err` above guarantees we never reach here on a handler error.
    ring_committed_cursors(state.durable_doorbell.as_ref(), &result.sequence_numbers)?;
    Ok(ImportResult {
        artifact_id: artifact_id.to_string(),
    })
}

/// Ring the durable doorbell for every committed global sequence number.
///
/// Called only after a handler succeeds, so the doorbell fires exactly once
/// per committed cursor and never on a handler error. The `i64 → u64`
/// conversion is checked: a negative (impossible-but-defensive) sequence
/// number fails closed rather than wrapping into a bogus cursor.
#[cfg(feature = "server")]
fn ring_committed_cursors(
    doorbell: &(dyn Fn(u64) + Send + Sync),
    sequence_numbers: &[i64],
) -> Result<(), ServerFnError> {
    for &sequence_number in sequence_numbers {
        let cursor = u64::try_from(sequence_number)
            .map_err(|_| ServerFnError::new("command returned an invalid delivery cursor"))?;
        doorbell(cursor);
    }
    Ok(())
}

/// Post a new comment anchored to the given span.
#[server]
pub async fn post_comment(
    artifact_id: String,
    body: String,
    anchor_id: String,
    text_quote: TextQuotePayload,
    text_position: TextPositionPayload,
    parent_id: Option<String>,
) -> Result<(), ServerFnError> {
    let state = app_state();
    let principal = state
        .identity
        .current_principal()
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))?;

    let artifact_stream_id = Uuid::parse_str(&artifact_id)
        .map_err(|e| ServerFnError::new(format!("invalid artifact id: {e}")))?;
    let comment_stream_id = Uuid::new_v5(&artifact_stream_id, b"comments");
    let command_id = state.id_port.next_uuid();
    let comment_id = state.id_port.next_uuid();
    let recorded_at = state.clock_port.now_millis();
    let event_id_start = state.id_port.next_event_id();

    let parent_uuid = parent_id
        .as_deref()
        .map(Uuid::parse_str)
        .transpose()
        .map_err(|e| ServerFnError::new(format!("invalid parent id: {e}")))?;

    if text_position.start > text_position.end {
        return Err(ServerFnError::new(
            "invalid text position: start must not exceed end",
        ));
    }

    let span = Span {
        anchor_id,
        text_quote: TextQuoteSelector {
            exact: text_quote.exact,
            prefix: text_quote.prefix,
            suffix: text_quote.suffix,
        },
        text_position: TextPositionSelector {
            start: text_position.start,
            end: text_position.end,
        },
    };

    let result = handle_anchor_comment(
        state.ledger_writer.as_ref(),
        state.ledger_reader.as_ref(),
        CommentCommandInput {
            artifact_stream_id,
            comment_stream_id,
            command_id,
            comment_id,
            recorded_at,
            event_id_start,
            actor: principal.actor,
        },
        body,
        span,
        parent_uuid,
    )
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    let [sequence_number] = result.sequence_numbers.as_slice() else {
        return Err(ServerFnError::new(
            "comment command must commit exactly one durable event",
        ));
    };
    let cursor = u64::try_from(*sequence_number)
        .map_err(|_| ServerFnError::new("comment command returned an invalid delivery cursor"))?;
    (state.durable_doorbell)(cursor);

    Ok(())
}

/// Load and render all comments for an artifact.
#[server]
pub async fn load_comments(artifact_id: String) -> Result<Vec<CommentPayload>, ServerFnError> {
    let state = app_state();
    let artifact_uuid = Uuid::parse_str(&artifact_id)
        .map_err(|e| ServerFnError::new(format!("invalid artifact id: {e}")))?;
    let comment_stream_id = Uuid::new_v5(&artifact_uuid, b"comments");

    let events = state
        .ledger_reader
        .load_events(comment_stream_id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    let view =
        CommentProjection::fold_with_renderer(comment_stream_id, &events, state.renderer.as_ref());

    Ok(view
        .comments
        .into_iter()
        .map(|c| CommentPayload {
            comment_id: c.comment_id.to_string(),
            author_id: c.author_id,
            body_html: c.body_html,
            anchor_id: c.anchor.anchor_id,
            text_quote: TextQuotePayload {
                exact: c.anchor.text_quote.exact.clone(),
                prefix: c.anchor.text_quote.prefix.clone(),
                suffix: c.anchor.text_quote.suffix.clone(),
            },
            text_position: TextPositionPayload {
                start: c.anchor.text_position.start,
                end: c.anchor.text_position.end,
            },
            parent_id: c.parent_id.map(|id| id.to_string()),
            recorded_at: c.recorded_at,
        })
        .collect())
}

/// Render a comment body preview as sanitized HTML.
#[server]
pub async fn preview_comment(body: String) -> Result<String, ServerFnError> {
    let state = app_state();
    state
        .renderer
        .render(RenderInput {
            markdown: body,
            provenance: ContentProvenance::Human,
        })
        .map(|o| o.html)
        .map_err(|e| ServerFnError::new(e.to_string()))
}

/// Best-effort injection of `data-anchor-id` attributes into rendered block tags.
/// Adds the attribute to the first opening tag of each top-level block element in
/// document order until the anchor list is exhausted. Nested block tags receive no
/// attribute.
#[cfg(feature = "server")]
fn inject_anchor_ids(html: &str, anchor_ids: &[String]) -> String {
    let mut out = String::with_capacity(html.len() + anchor_ids.len() * 40);
    let mut anchor_iter = anchor_ids.iter();
    let mut in_tag = false;
    let mut tag_name = String::new();
    let mut chars = html.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '<' if !in_tag => {
                out.push('<');
                if chars.peek() == Some(&'/') {
                    // Closing tag — pass through without tracking.
                    continue;
                }
                in_tag = true;
                tag_name.clear();
            }
            ' ' | '>' | '/' if in_tag && !tag_name.is_empty() => {
                if is_block_tag(&tag_name) && c == ' ' {
                    out.push(' ');
                    if let Some(anchor) = anchor_iter.next() {
                        out.push_str("data-anchor-id=\"");
                        out.push_str(anchor);
                        out.push_str("\" ");
                    }
                    in_tag = false;
                    tag_name.clear();
                } else if c == '>' {
                    if is_block_tag(&tag_name) {
                        if let Some(anchor) = anchor_iter.next() {
                            out.push_str(" data-anchor-id=\"");
                            out.push_str(anchor);
                            out.push('"');
                        }
                    }
                    out.push('>');
                    in_tag = false;
                    tag_name.clear();
                } else {
                    out.push(c);
                }
            }
            c if in_tag && c.is_ascii_alphabetic() => {
                tag_name.push(c);
                out.push(c);
            }
            _ => {
                if in_tag && !tag_name.is_empty() && c == ' ' {
                    if is_block_tag(&tag_name) {
                        out.push(' ');
                        if let Some(anchor) = anchor_iter.next() {
                            out.push_str("data-anchor-id=\"");
                            out.push_str(anchor);
                            out.push_str("\" ");
                        }
                    }
                    tag_name.clear();
                }
                out.push(c);
            }
        }
    }

    out
}

#[cfg(feature = "server")]
fn is_block_tag(name: &str) -> bool {
    matches!(
        name,
        "h1" | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "p"
            | "li"
            | "ul"
            | "ol"
            | "pre"
            | "blockquote"
            | "table"
            | "hr"
    )
}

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
        Self {
            palette_open,
            sheet_open,
        }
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
/// Wraps `Shell` for the `/session/:id` route. The id is a UUID artifact stream id.
#[component]
fn Session(id: String) -> Element {
    let resource = use_resource(use_reactive!(|id| async move { load_artifact(id).await }));

    match &*resource.read_unchecked() {
        Some(Ok(artifact)) => rsx! {
            Shell {
                title: artifact.title.clone(),
                version: artifact.version,
                html: artifact.html.clone(),
                anchor_ids: artifact.anchor_ids.clone(),
                artifact_id: id.clone(),
            }
        },
        Some(Err(e)) => rsx! {
            main { class: "flex-1 overflow-auto p-doc-padding",
                p { class: "text-doc-body text-ink", "Failed to load artifact: {e}" }
            }
        },
        None => rsx! {
            main { class: "flex-1 overflow-auto p-doc-padding",
                p { class: "text-doc-body text-ink", "Loading artifact..." }
            }
        },
    }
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

#[cfg(all(test, feature = "server"))]
mod doorbell_tests {
    use std::cell::RefCell;

    use super::ring_committed_cursors;

    thread_local! {
        static RECORDED: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    }

    fn recorded_doorbell(cursor: u64) {
        RECORDED.with(|cell| cell.borrow_mut().push(cursor));
    }

    fn take_recorded() -> Vec<u64> {
        RECORDED.with(|cell| cell.borrow_mut().drain(..).collect())
    }

    #[test]
    fn rings_each_committed_cursor_exactly_once() {
        let doorbell = recorded_doorbell as fn(u64);
        ring_committed_cursors(&doorbell, &[3, 7, 11]).expect("valid cursors should ring");
        assert_eq!(take_recorded(), vec![3, 7, 11]);
    }

    #[test]
    fn rings_nothing_for_empty_sequence_list() {
        let doorbell = recorded_doorbell as fn(u64);
        ring_committed_cursors(&doorbell, &[]).expect("empty list is a no-op");
        assert!(take_recorded().is_empty());
    }

    #[test]
    fn rejects_negative_sequence_with_checked_conversion() {
        let doorbell = recorded_doorbell as fn(u64);
        let result = ring_committed_cursors(&doorbell, &[3, -1, 7]);
        assert!(result.is_err(), "negative sequence must fail closed");
        // The valid cursor before the invalid one rings; the negative aborts
        // before reaching later entries. In production every sequence_number
        // is a positive BIGSERIAL, so all ring.
        assert_eq!(take_recorded(), vec![3]);
    }
}
