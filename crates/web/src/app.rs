//! Leptos application shell and top-level components.

use leptos::prelude::*;
use leptos_meta::{provide_meta_context, MetaTags, Stylesheet, Title};
use leptos_router::{
    components::{Route, Router, Routes},
    StaticSegment,
};
use crate::components::Shell;

/// Server-side HTML shell wrapping the application.
pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <AutoReload options=options.clone() />
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

/// Root application component.
#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    view! {
        <Stylesheet id="leptos" href="/pkg/ideapot.css"/>
        <Title text="IdeaPot"/>
        <Router>
            <Routes fallback=|| view! { <main>"Page not found."</main> }.into_view()>
                <Route path=StaticSegment("") view=WorkspaceShell/>
            </Routes>
        </Router>
    }
}

/// Zero-prop route wrapper around [`Shell`] — leptos_router requires the route
/// view to be callable with no arguments (`Fn<()>`); [`Shell`] takes an optional
/// `initial_palette_open` prop, so it is wrapped here.
#[component]
fn WorkspaceShell() -> impl IntoView {
    view! { <Shell/> }
}
