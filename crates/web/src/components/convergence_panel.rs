//! Convergence panel placeholder (Story 1.7a, Task 2).
//!
//! Skeleton: a right-hand panel placeholder. Real convergence content
//! (proposals, variants, votes) arrives in Epic 6/7.

use leptos::prelude::*;

/// Right Convergence panel — proposals, variants, votes surface.
/// ARIA landmark is the enclosing `<aside aria-label="Convergence">`.
#[component]
pub fn ConvergencePanel() -> impl IntoView {
    view! {
        <div class="flex h-full flex-col gap-2 p-4">
            <h2 class="text-ui-label text-ink-soft uppercase">"Convergence"</h2>
            <p class="text-ui text-ink-faint">"Panel placeholder."</p>
        </div>
    }
}
