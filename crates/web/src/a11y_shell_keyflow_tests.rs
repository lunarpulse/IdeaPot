//! SSR structural a11y assertions for the shell key flow (Story 1.7a, AC3).
//!
//! These render the shell / palette via Leptos SSR (`.to_html()`) and assert
//! the accessibility floor: ARIA landmarks, command-palette dialog role,
//! aria-live region, and that the registered navigation shortcuts appear in the
//! command list. The xtask `A11yShellKeyflow` gate runs these via
//! `cargo test -p ideapot-web --features ssr -- a11y_shell_keyflow`.

use leptos::prelude::*;

use crate::components::Shell;

/// Render the shell inside a fresh reactive owner so `<For>` (the command list)
/// has a scope to track keys under. The landmarks test does not strictly need
/// this (its palette is closed), but every render uses it for uniformity.
fn render_shell(initial_palette_open: bool) -> String {
    let owner = Owner::new();
    owner.set();
    view! {
        <Shell initial_palette_open=initial_palette_open/>
    }
    .to_html()
}

/// The shell renders all three ARIA landmarks (rail, document, convergence).
#[test]
fn a11y_shell_keyflow_landmarks() {
    let html = render_shell(false);
    assert!(html.contains("<nav"), "shell missing <nav> landmark");
    assert!(html.contains("<main"), "shell missing <main> landmark");
    assert!(html.contains("<aside"), "shell missing <aside> landmark");
    assert!(html.contains("aria-label=\"Outline\""), "rail missing aria-label");
    assert!(
        html.contains("aria-label=\"Convergence\""),
        "convergence panel missing aria-label"
    );
}

/// The shell carries an `aria-live="polite"` region for future announcements.
#[test]
fn a11y_shell_keyflow_live_region() {
    let html = render_shell(false);
    assert!(
        html.contains("aria-live=\"polite\""),
        "shell missing aria-live region"
    );
}

/// The command palette renders `role="dialog"` + `aria-modal="true"` when open,
/// and lists every registered navigation shortcut (AC2 DoD rule, UX-DR27).
#[test]
fn a11y_shell_keyflow_palette_dialog_and_commands() {
    let html = render_shell(true);
    assert!(
        html.contains("role=\"dialog\""),
        "command palette missing role=dialog"
    );
    assert!(
        html.contains("aria-modal=\"true\""),
        "command palette missing aria-modal=true"
    );
    // Registered navigation chords must appear in the rendered command list.
    for (shortcut, label) in [
        ("g h", "Go to Home"),
        ("g e", "Go to Document"),
        ("g d", "Go to DAG"),
        ("g i", "Go to Inbox"),
        ("g ,", "Go to Settings"),
    ] {
        assert!(
            html.contains(label),
            "command list missing label {label:?}"
        );
        assert!(
            html.contains(shortcut),
            "command list missing shortcut {shortcut:?}"
        );
    }
}
