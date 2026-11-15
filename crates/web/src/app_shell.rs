//! The application shell: the frame every screen renders inside.
//!
//! * A skip link is the first stop; the person's workspace navigation, the
//!   context header of an accessible topic and the screen follow; a signed-out
//!   visitor gets an app bar (product name and display language) instead.
//! * Everything the shell knows about a topic comes from the signed-in
//!   person's own topic list (see `workspace_nav`) and lives in the
//!   epoch-keyed `ShellFrame`, so a permission change that bumps the epoch
//!   unmounts it in the same render as the protected screen. A topic whose
//!   frame shows its refusal is not named while the list still holds it.
//! * The signed-in identity is the one the server's authentication layer put
//!   into the request (`SignedInWire`); the client never supplies it.
//! * A screen that fails to render is replaced by a catalog error screen inside
//!   the frame; the error's own text is never shown.

use dioxus::prelude::*;
use ideapot_wire::SignedInWire;

use crate::context_header::{
    AreaHeading, ContextHeader, HeaderShown, RefusedTopic, StandInHeading, TopicContext,
};
use crate::controls::{ActionControl, ActionKind};
use crate::i18n::{use_text, Msg};
use crate::live_updates::{LiveConnection, LiveState};
use crate::locale_switch::LocaleSwitch;
use crate::page_title::PageTitle;
use crate::routes::Route;
use crate::workspace_nav::{
    nav_model, topic_id_of, use_nav_control, use_topic_list, Area, NavControl, NavToggle,
    WorkspaceNav,
};

/// Who the current HTML request is signed in as. The server's authentication
/// layer puts [`SignedInWire`] into the request when the session is valid; a
/// request without a session (or a non-HTML request) has none. Only `App` calls
/// this, inside `use_server_cached`, so SSR and the client share one value.
#[cfg(feature = "server")]
pub(crate) fn request_identity() -> Option<SignedInWire> {
    dioxus::fullstack::FullstackContext::current()?.extension::<SignedInWire>()
}

/// Outside the server build there is no request to read; the client gets the
/// server's value through `use_server_cached`, and tests mount a provider.
#[cfg(not(feature = "server"))]
pub(crate) fn request_identity() -> Option<SignedInWire> {
    None
}

/// Shared frame rendered around every route (`#[layout(AppLayout)]` on `Route`).
#[component]
pub(crate) fn AppLayout() -> Element {
    let t = use_text();
    let notification = use_signal(|| None::<ideapot_wire::ChangeNotificationWire>);
    let epoch = use_signal(|| 0_u64);
    let applied = use_signal(|| None::<String>);
    use_context_provider(|| LiveState {
        notification,
        #[cfg(feature = "web")]
        epoch,
        applied,
    });
    // Unresolved handoff requests outlive the epoch-keyed protected subtree.
    crate::artifacts::handoff::use_handoff_commands_provider();
    let route = use_route::<Route>();
    let identity = try_use_context::<Option<SignedInWire>>().flatten();
    // The sign-in screen is the signed-out frame even when a session exists.
    let identity = identity.filter(|_| !matches!(route, Route::Login {}));
    rsx! {
        ShellFrame { key: "{epoch}", route: route.clone(), identity: identity.clone() }
        if identity.is_some() {
            LiveConnection {}
        }
        p { role: "status", class: "visually-hidden",
            if let Some(cursor) = applied() {
                span { key: "{cursor}", "{t.get(Msg::ViewRefreshed)}" }
            }
        }
    }
}

/// The protected part of the shell. Keyed by the live epoch in `AppLayout`.
#[component]
fn ShellFrame(route: Route, identity: Option<SignedInWire>) -> Element {
    let t = use_text();
    let control = use_nav_control();
    // A signed-out visitor never reads the topic list.
    let topic_id = identity
        .as_ref()
        .and_then(|_| topic_id_of(&route).map(str::to_owned));
    // The topic frame tells the shell which topic it refuses; the list then
    // names it nowhere (see `use_topic_list`).
    let refused = use_signal(|| None::<String>);
    use_context_provider(|| RefusedTopic(refused));
    let topics = use_topic_list(&route, topic_id);
    let model = nav_model(&route, topics.as_deref());
    let title = model.topic_title();
    let header = model.current.as_ref().map(|current| {
        (
            current.area.label(),
            current.title.clone(),
            current.id.clone(),
            current.area,
        )
    });
    // An area screen has no heading of its own while the shell may not name the
    // topic (refused, missing, malformed, list loading or failed): its area name
    // is the page's one h1, the same for every such address. The topic frame's
    // screens (`TopicFrame`) bring their own refusal heading.
    let fallback_area = (header.is_none()
        && !matches!(
            route,
            Route::Topic { .. }
                | Route::Evidence { .. }
                | Route::Understanding { .. }
                | Route::Decision { .. }
                | Route::Concepts { .. }
                | Route::ImpactReview { .. }
                | Route::Artifacts { .. }
                | Route::Handoff { .. }
        ))
    .then(|| Area::of(&route).map(Area::label))
    .flatten();
    // What the topic frame and the context header share; it lives and dies
    // with this epoch-keyed frame, like everything else about a topic.
    TopicContext::provide();
    // Screens that stand in for a topic surface read whether the context header
    // (the page's h1) is shown, so the page keeps exactly one h1.
    let header_shown = use_signal(|| false);
    use_context_provider(|| HeaderShown(header_shown));
    {
        let has_header = header.is_some();
        let mut shown = header_shown;
        use_effect(use_reactive!(|has_header| shown.set(has_header)));
    }
    let body = rsx! {
        ShellBody { control, route: route.clone(), Outlet::<Route> {} }
    };
    rsx! {
        a { class: "skip-link", href: "#main-content", "{t.get(Msg::SkipToContent)}" }
        PageTitle { route: route.clone(), topic: title }
        match identity {
            Some(identity) => rsx! {
                div { class: "app-frame",
                    WorkspaceNav { model: model.clone(), identity, control }
                    div { class: "app-content",
                        NavToggle { control }
                        if let Some((area, title, topic_id, area_kind)) = header {
                            ContextHeader { area, title, topic_id, area_kind }
                        } else if let Some(area) = fallback_area {
                            AreaHeading { area }
                        }
                        {body}
                    }
                }
            },
            None => rsx! {
                div { class: "app-frame app-frame--signed-out",
                    header { class: "app-bar",
                        span { "{t.get(Msg::ProductName)}" }
                        LocaleSwitch { return_to: model.return_to.clone() }
                    }
                    {body}
                }
            },
        }
    }
}

/// The screen's wrapper: the skip link's target, and the boundary that turns a
/// screen that fails to render into the catalog error screen while the rest of
/// the shell stays.
#[component]
pub(crate) fn ShellBody(control: NavControl, route: Route, children: Element) -> Element {
    let at = route;
    rsx! {
        div {
            id: "main-content",
            class: "app-main",
            tabindex: "-1",
            onmounted: move |event: MountedEvent| {
                let mut control = control;
                control.set_main(event.data());
            },
            ErrorBoundary {
                handle_error: move |errors: ErrorContext| rsx! {
                    ShellErrorScreen { errors, route: at.clone() }
                },
                {children}
            }
        }
    }
}

/// What a screen shows when it could not be rendered. It never reads the error.
/// Moving to another address (the home link, a navigation link) clears the
/// boundary, so the next screen renders instead of the old error screen.
#[component]
fn ShellErrorScreen(errors: ErrorContext, route: Route) -> Element {
    let t = use_text();
    let failed_at = use_hook(|| route.clone());
    {
        let errors = errors.clone();
        use_effect(use_reactive!(|route| {
            if route != failed_at {
                errors.clear_errors();
            }
        }));
    }
    #[cfg(feature = "server")]
    dioxus::fullstack::FullstackContext::commit_http_status(
        dioxus::fullstack::StatusCode::INTERNAL_SERVER_ERROR,
        None,
    );
    rsx! {
        main { class: "screen",
            div { class: "screen-column",
                StandInHeading { "{t.get(Msg::ShellErrorHeading)}" }
                p { "{t.get(Msg::ShellErrorBody)}" }
                div { class: "action-row",
                    ActionControl {
                        id: "shell-error-retry",
                        label: t.get(Msg::ShellErrorRetry).into_owned(),
                        kind: ActionKind::Primary,
                        onclick: move |_| errors.clear_errors(),
                    }
                    Link { to: Route::Home {}, class: "link-control", "{t.get(Msg::GoHome)}" }
                }
            }
        }
    }
}
