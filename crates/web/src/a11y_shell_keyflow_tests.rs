use dioxus::prelude::*;

use crate::components::Shell;

fn render_shell(initial_palette_open: bool) -> String {
    if initial_palette_open {
        let mut vdom = VirtualDom::new(|| rsx! { Shell { initial_palette_open: true } });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    } else {
        let mut vdom = VirtualDom::new(|| rsx! { Shell {} });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }
}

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

#[test]
fn a11y_shell_keyflow_live_region() {
    let html = render_shell(false);
    assert!(
        html.contains("aria-live=\"polite\""),
        "shell missing aria-live region"
    );
}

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
