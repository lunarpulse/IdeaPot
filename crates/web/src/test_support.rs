// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Helpers the unit tests of this crate share.

use std::rc::Rc;

use dioxus::history::{provide_history_context, MemoryHistory};
use dioxus::prelude::*;

/// Whether `text` holds anything shaped like a UUID: 36 bytes of hex digits
/// and hyphens at the 8-4-4-4-12 positions, whatever precedes or follows.
pub(crate) fn has_uuid(text: &str) -> bool {
    text.as_bytes().windows(36).any(|window| {
        window.iter().enumerate().all(|(index, byte)| {
            if [8, 13, 18, 23].contains(&index) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    })
}

/// The whole router at `path`, as the server renders a request: the locale and
/// the signed-in identity are the contexts `App` provides. `topics` is the
/// signed-in person's topic list as the browser's read would have produced it
/// (the server never reads it); `None` leaves the shell without topic information.
#[component]
pub(crate) fn RoutedApp(
    path: String,
    locale: ideapot_wire::UiLocale,
    identity: Option<ideapot_wire::SignedInWire>,
    #[props(default)] topics: Option<Vec<ideapot_wire::TopicListItemWire>>,
    #[props(default)] refusal: Option<crate::refusal::Refusal>,
) -> Element {
    use_hook(|| provide_history_context(Rc::new(MemoryHistory::with_initial_path(&path))));
    use_context_provider(|| locale);
    use_context_provider(|| identity);
    if let Some(topics) = topics {
        use_context_provider(|| crate::workspace_nav::SeededTopicList(topics));
    }
    if let Some(refusal) = refusal {
        use_context_provider(|| crate::routes::SeededRefusal(refusal));
    }
    rsx! { Router::<crate::routes::Route> {} }
}

/// The same, with the topic read refused by code.
pub(crate) fn render_refused(
    path: &str,
    locale: ideapot_wire::UiLocale,
    identity: Option<ideapot_wire::SignedInWire>,
    topics: Option<Vec<ideapot_wire::TopicListItemWire>>,
) -> String {
    let mut vdom = VirtualDom::new_with_props(
        RoutedApp,
        RoutedAppProps {
            path: path.to_owned(),
            locale,
            identity,
            topics,
            refusal: Some(crate::refusal::Refusal::TopicUnavailable),
        },
    );
    vdom.rebuild_in_place();
    dioxus_ssr::render(&vdom)
}

pub(crate) fn render_routed(
    path: &str,
    locale: ideapot_wire::UiLocale,
    identity: Option<ideapot_wire::SignedInWire>,
) -> String {
    render_routed_with_topics(path, locale, identity, None)
}

pub(crate) fn render_routed_with_topics(
    path: &str,
    locale: ideapot_wire::UiLocale,
    identity: Option<ideapot_wire::SignedInWire>,
    topics: Option<Vec<ideapot_wire::TopicListItemWire>>,
) -> String {
    let mut vdom = VirtualDom::new_with_props(
        RoutedApp,
        RoutedAppProps {
            path: path.to_owned(),
            locale,
            identity,
            topics,
            refusal: None,
        },
    );
    vdom.rebuild_in_place();
    dioxus_ssr::render(&vdom)
}
