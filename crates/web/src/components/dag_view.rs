//! DAG view placeholder (Story 1.7a, Task 2).
//!
//! Skeleton: an empty canvas placeholder for the provenance DAG. The DAG is a
//! toggled third view (replaces the document column when active). Real canvas
//! (pan/zoom/time-scrub, node rendering) arrives in Story 10.1.

use leptos::prelude::*;

/// Provenance DAG canvas placeholder. Toggled via `g d`. Receives focus after
/// the switch (focus lands on the primary heading).
#[component]
pub fn DagView() -> impl IntoView {
    view! {
        <section class="flex h-full items-center justify-center">
            <h1 tabindex="-1" autofocus class="text-doc-h2 text-ink">
                "Provenance DAG"
            </h1>
        </section>
    }
}
