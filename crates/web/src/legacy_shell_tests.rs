//! SSR tests of the previous generation's shell chrome — `Shell`, the command
//! palette and the application header. The product no longer renders them (D68),
//! but the files are preserved, so their behavior stays tested. The names start
//! with `legacy_shell_`, outside the `a11y_shell_keyflow` gate filter: the gate
//! covers the shell the product renders.

use crate::components::app_header::AppHeader;
use crate::components::command_palette::{CommandPalette, CommandRegistry};
use crate::components::document_view::{DocumentView, SelectionInfo};
use crate::components::Shell;
use dioxus::prelude::*;
use std::cell::Cell;

thread_local! {
    static CAPTURED_REGISTRY: Cell<Option<CommandRegistry>> = const { Cell::new(None) };
}

/// Test-only component that invokes the registered `comment-on-selection`
/// command action from inside the VDOM so the callback can read and write
/// signals.
#[component]
fn CommandInvoker() -> Element {
    let registry = use_context::<CommandRegistry>();
    use_hook(|| {
        if let Some(cmd) = registry
            .commands()
            .into_iter()
            .find(|c| c.id == "comment-on-selection")
        {
            cmd.action.call(());
        }
    });
    rsx! { div {} }
}

/// Test-only component that exposes the current `composer_open` and
/// `selection` signal values as `data-*` attributes so SSR tests can observe
/// the transition.
#[component]
fn ComposerStateReader() -> Element {
    let ctx = crate::components::shell::SHELL_COMMENT_SELECTION.with(|s| {
        s.borrow()
            .expect("Shell should have created CommentSelection")
    });
    rsx! {
        div {
            "data-composer-open": "{*ctx.composer_open.read()}",
            "data-selection": "{ctx.selection.read().is_some()}",
        }
    }
}

/// Mirrors the previous generation's `AppLayout`: provides a `CommandRegistry`
/// and `ChromeModal` via context and renders `Shell` plus the `CommandPalette`
/// so palette/dialog/command/sheet-exclusion assertions remain valid after both
/// were lifted out of `Shell`. For Story 1.9 it also renders test-only helpers
/// that invoke the `comment-on-selection` action and expose the resulting
/// `composer_open` signal for SSR keyflow verification.
#[component]
fn ShellHarness(
    #[props(default)] initial_palette_open: bool,
    #[props(default)] artifact_id: String,
) -> Element {
    let commands = use_signal(Vec::<crate::components::command_palette::Command>::new);
    let registry = CommandRegistry::new(commands);
    CAPTURED_REGISTRY.with(|r| r.set(Some(registry)));
    use_context_provider(|| registry);

    let palette_open = use_signal(move || initial_palette_open);
    let sheet_open = use_signal(|| None::<crate::components::shell::SheetPanel>);
    let chrome_modal = crate::routes::ChromeModal::new(palette_open, sheet_open);
    use_context_provider(|| chrome_modal);

    rsx! {
        Shell {
            artifact_id: artifact_id.clone(),
        }
        CommandPalette {}
        CommandInvoker {}
        ComposerStateReader {}
    }
}

fn render_shell(initial_palette_open: bool) -> String {
    let mut vdom = VirtualDom::new_with_props(
        ShellHarness,
        ShellHarnessProps {
            initial_palette_open,
            artifact_id: String::new(),
        },
    );
    vdom.rebuild_in_place();
    dioxus_ssr::render(&vdom)
}

/// The previous generation's whole chrome at once: header (theme toggle and
/// `⌘K` trigger), `Shell` with its commands, and the palette dialog open. The
/// positive control of the product shell's "no retired chrome" test.
#[component]
fn RetiredChromeHarness() -> Element {
    let commands = use_signal(Vec::<crate::components::command_palette::Command>::new);
    let registry = CommandRegistry::new(commands);
    use_context_provider(|| registry);
    let palette_open = use_signal(|| true);
    let sheet_open = use_signal(|| None::<crate::components::shell::SheetPanel>);
    let chrome_modal = crate::routes::ChromeModal::new(palette_open, sheet_open);
    use_context_provider(|| chrome_modal);
    let dark_mode = use_signal(|| false);
    rsx! {
        AppHeader { dark_mode }
        Shell { artifact_id: String::new() }
        CommandPalette {}
    }
}

pub(crate) fn render_retired_chrome() -> String {
    let mut vdom = VirtualDom::new(RetiredChromeHarness);
    vdom.rebuild_in_place();
    dioxus_ssr::render(&vdom)
}

#[test]
fn legacy_shell_landmarks() {
    let html = render_shell(false);
    assert!(html.contains("<nav"), "shell missing <nav> landmark");
    assert!(html.contains("<main"), "shell missing <main> landmark");
    assert!(html.contains("<aside"), "shell missing <aside> landmark");
    assert!(
        html.contains("aria-label=\"Outline\""),
        "rail missing aria-label"
    );
    assert!(
        html.contains("aria-label=\"Convergence\""),
        "convergence panel missing aria-label"
    );
}

#[test]
fn legacy_shell_live_region() {
    let html = render_shell(false);
    assert!(
        html.contains("aria-live=\"polite\""),
        "shell missing aria-live region"
    );
}

#[test]
fn legacy_shell_palette_dialog_and_commands() {
    let html = render_shell(true);
    assert!(
        html.contains("role=\"dialog\""),
        "command palette missing role=dialog"
    );
    assert!(
        html.contains("aria-modal=\"true\""),
        "command palette missing aria-modal=true"
    );
    // `g h` remains registered (now as route navigation, not a view toggle).
    for (shortcut, label) in [
        ("g h", "Go to Home"),
        ("g e", "Go to Document"),
        ("g d", "Go to DAG"),
        ("g i", "Go to Inbox"),
        ("g ,", "Go to Settings"),
        ("c", "Comment on selection"),
    ] {
        assert!(html.contains(label), "command list missing label {label:?}");
        assert!(
            html.contains(shortcut),
            "command list missing shortcut {shortcut:?}"
        );
    }
}

#[test]
fn legacy_shell_c_opens_comment_composer() {
    CAPTURED_REGISTRY.with(|r| r.set(None));
    crate::components::shell::SHELL_COMMENT_SELECTION.with(|s| *s.borrow_mut() = None);
    crate::components::shell::SHELL_INITIAL_SELECTION.with(|s| {
        *s.borrow_mut() = Some(SelectionInfo {
            anchor_id: "anchor-1".to_string(),
            exact: "selected text".to_string(),
            prefix: "prefix ".to_string(),
            suffix: " suffix".to_string(),
            start: 7,
            end: 19,
        });
    });

    let mut vdom = VirtualDom::new_with_props(
        ShellHarness,
        ShellHarnessProps {
            initial_palette_open: false,
            artifact_id: "test-artifact".to_string(),
        },
    );
    vdom.rebuild_in_place();
    let html = dioxus_ssr::render(&vdom);
    assert!(
        html.contains("data-selection=\"true\""),
        "a selection should be present for the comment command"
    );
    assert!(
        html.contains("data-composer-open=\"true\""),
        "comment-on-selection action should open the composer"
    );
}

#[test]
fn legacy_shell_document_view_renders_artifact_content() {
    let mut vdom = VirtualDom::new(|| {
        rsx! {
            DocumentView {
                title: "Artifact Title".to_owned(),
                version: 3,
                html: "<p data-anchor-id=\"abc\">Paragraph</p>".to_owned(),
                anchor_ids: vec!["abc".to_owned()],
            }
        }
    });
    vdom.rebuild_in_place();
    let html = dioxus_ssr::render(&vdom);
    assert!(
        html.contains("<h1"),
        "document view must render an h1 title"
    );
    assert!(
        html.contains("Artifact Title"),
        "h1 must contain artifact title"
    );
    assert!(
        html.contains("data-anchor-ids=\"abc\""),
        "article must expose anchor ids"
    );
    assert!(
        html.contains("<p data-anchor-id=\"abc\">Paragraph</p>"),
        "rendered HTML body must be preserved"
    );
    assert!(
        html.contains("Version 3"),
        "version metadata must be visible"
    );
}
