//! The header of every surface of a topic the viewer may open: the area's name
//! and the topic's title, which is the page's one level-one heading. The shell
//! renders it only for a topic found in the viewer's own topic list, so a
//! refused, missing or malformed topic never gets one.

use dioxus::prelude::*;

use crate::i18n::{use_text, Msg};

#[component]
pub(crate) fn ContextHeader(area: Msg, title: String) -> Element {
    let t = use_text();
    let area = t.get(area);
    rsx! {
        header { class: "context-header", "data-component": "context-header",
            p { class: "type-meta", "{area}" }
            h1 { class: "type-heading", "{title}" }
        }
    }
}

/// The page's one level-one heading on an area screen the shell may not give a
/// context header: the area's name only, never a topic title or id.
#[component]
pub(crate) fn AreaHeading(area: Msg) -> Element {
    let t = use_text();
    let area = t.get(area);
    rsx! {
        h1 { class: "type-heading area-heading", "{area}" }
    }
}

/// Whether the shell currently shows the context header (whose title is the
/// page's `h1`). The shell provides it; a screen reads it through
/// [`StandInHeading`].
#[derive(Clone, Copy)]
pub(crate) struct HeaderShown(pub(crate) Signal<bool>);

/// The heading of a screen that stands in for a topic surface (refusal, load
/// failure, render failure). It is the page's one `h1` unless the context header
/// already is, in which case it is an `h2`.
#[component]
pub(crate) fn StandInHeading(children: Element) -> Element {
    let header_shown = try_use_context::<HeaderShown>().is_some_and(|shown| (shown.0)());
    rsx! {
        if header_shown {
            h2 { class: "type-heading", {children} }
        } else {
            h1 { class: "type-heading", {children} }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[component]
    fn Harness(header_shown: Option<bool>) -> Element {
        let shown = use_signal(|| header_shown.unwrap_or(false));
        if header_shown.is_some() {
            use_context_provider(|| HeaderShown(shown));
        }
        rsx! { StandInHeading { "Topic unavailable" } }
    }

    fn render(header_shown: Option<bool>) -> String {
        let mut vdom = VirtualDom::new_with_props(Harness, HarnessProps { header_shown });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn a_stand_in_heading_is_the_one_h1_unless_the_context_header_is() {
        for none_or_hidden in [render(None), render(Some(false))] {
            assert!(none_or_hidden.contains("<h1"), "{none_or_hidden}");
            assert!(!none_or_hidden.contains("<h2"), "{none_or_hidden}");
        }
        let under_header = render(Some(true));
        assert!(under_header.contains("<h2"), "{under_header}");
        assert!(!under_header.contains("<h1"), "{under_header}");
    }
}
