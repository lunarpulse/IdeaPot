//! Document view placeholder (Story 1.7a, Task 2).
//!
//! Skeleton: placeholder centered in the 64ch reading measure. Real document
//! rendering (markdown, anchored comments) arrives in later stories.

use leptos::prelude::*;

/// The hero reading surface. Content capped at the 64ch measure (UX-DR22).
/// Receives focus after `g e` (focus lands on the primary heading).
#[component]
pub fn DocumentView() -> impl IntoView {
    view! {
        <article class="mx-auto w-full" style:max-width="var(--reading-measure)">
            <h1 tabindex="-1" autofocus class="text-doc-h2 text-ink">
                "Document"
            </h1>
            <p class="mt-4 text-doc-body text-doc-ink">
                "Document content placeholder."
            </p>
        </article>
    }
}
