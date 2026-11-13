//! Bringing a section of a screen into view once the screen has drawn it.

use dioxus::prelude::*;

/// Scrolls the element with `id` into view as soon as it exists (polled for
/// about two seconds). The router's history push does not scroll to a fragment
/// the way a document navigation does, and a screen draws its sections after its
/// read completes.
pub(crate) fn scroll_into_view_when_drawn(id: &str) {
    let _ = document::eval(&format!(
        "let tries = 0; const timer = setInterval(() => {{ const section = document.getElementById('{id}'); if (section) {{ section.scrollIntoView(); clearInterval(timer); }} else if (++tries > 40) {{ clearInterval(timer); }} }}, 50);"
    ));
}

/// Focuses the screen wrapper (`#main-content`) after the browser and the
/// renderer have settled: a fragment navigation blurs the active element, and
/// the destination draws after the click, so a focus call made during the click
/// is lost. Two animation frames later it sticks; nothing scrolls.
pub(crate) fn focus_main_when_settled() {
    let _ = document::eval(
        "requestAnimationFrame(() => requestAnimationFrame(() => document.getElementById('main-content')?.focus({ preventScroll: true })));",
    );
}
