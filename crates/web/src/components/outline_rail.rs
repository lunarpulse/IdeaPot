//! Outline rail placeholder (Story 1.7a, Task 2).
//!
//! Skeleton: an empty rail with a section heading and placeholder outline
//! items. Real outline content (section status, active markers) arrives in
//! later Epic 1/3 stories.

use leptos::prelude::*;

/// Left outline rail — navigation/structure surface. ARIA landmark is the
/// enclosing `<nav aria-label="Outline">` in the shell.
#[component]
pub fn OutlineRail() -> impl IntoView {
    view! {
        <div class="flex h-full flex-col gap-2 p-4">
            <h2 class="text-ui-label text-ink-soft uppercase">"Outline"</h2>
            <ul class="flex flex-col gap-1">
                <li class="text-ui text-ink-soft">"Section placeholder"</li>
                <li class="text-ui text-ink-faint">"Section placeholder"</li>
                <li class="text-ui text-ink-faint">"Section placeholder"</li>
            </ul>
        </div>
    }
}
