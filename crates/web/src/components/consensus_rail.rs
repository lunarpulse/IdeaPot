//! Consensus rail placeholder (Story 1.7a, Task 2).
//!
//! Skeleton: a thin vertical strip between the document column and the
//! Convergence panel. Real consensus weight/health visualization arrives in
//! later stories.

use leptos::prelude::*;

/// Thin consensus indicator rail (~14px). Not an ARIA landmark — a visual
/// divider that will carry per-section consensus weight in later epics.
#[component]
pub fn ConsensusRail() -> impl IntoView {
    view! {
        <div
            class="h-full w-full border-x border-rule bg-surface-base"
            aria-hidden="true"
        ></div>
    }
}
