//! Session-list home — the app's entry surface (Story 1.7b, AC1 / Task 2).
//!
//! Per UX-DR23 a Member always enters through the session list, never lands
//! single-session-direct. `/` renders this page; picking a session navigates
//! to `/session/:id` (the workspace `Shell`). The list renders static
//! placeholder data — no domain model, no server functions. Rich garnish
//! (section progress, ratified count, cost fact, "awaiting you", `⏸ Paused`)
//! is reserved as empty slots so later epics (E3/E7/E8/E11) are additive and
//! never force a reflow.
//!
//! Layout spec: DESIGN.md card patterns + UX-DR23 row data (deferred). Header
//! chrome is provided by `AppLayout`'s `AppHeader` — this component renders
//! only page content inside a `<main>` landmark.

use dioxus::prelude::*;

use crate::routes::Route;

/// One static placeholder session row. Real session data arrives with the
/// artifact-import story (1.8) and the sessions domain model.
struct PlaceholderSession {
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    last_active: &'static str,
}

/// The 3–5 placeholder sessions shown on the home page. Static, client-side,
/// no backend wiring.
static PLACEHOLDER_SESSIONS: &[PlaceholderSession] = &[
    PlaceholderSession {
        id: "sprint-12-prd-review",
        title: "PRD Review — Sprint 12",
        subtitle: "Final convergence on the release scope.",
        last_active: "2h ago",
    },
    PlaceholderSession {
        id: "architecture-decision-log",
        title: "Architecture Decision Log",
        subtitle: "System design convergence for Epic 2.",
        last_active: "yesterday",
    },
    PlaceholderSession {
        id: "onboarding-copy-revision",
        title: "Onboarding Copy Revision",
        subtitle: "Drafting first-run wording with the team.",
        last_active: "3d ago",
    },
    PlaceholderSession {
        id: "grounding-policy-walkthrough",
        title: "Grounding Policy Walkthrough",
        subtitle: "Reviewing source-grounded citation rules.",
        last_active: "last week",
    },
];

/// The session-list home page. `empty` overrides the populated list to render
/// the empty state (used by tests; default is the populated list).
#[component]
pub fn SessionListHome(#[props(default)] empty: bool) -> Element {
    rsx! {
        main {
            class: "flex-1 overflow-auto bg-surface-page font-ui text-ink",
            div { class: "mx-auto w-full max-w-3xl px-4 py-8",
                // Focus lands here on page load — the entry surface's heading,
                // not the `<main>` landmark (review fix, Story 1.7b).
                h1 {
                    class: "text-display text-ink",
                    tabindex: "-1",
                    autofocus: true,
                    "Sessions"
                }

                if empty || PLACEHOLDER_SESSIONS.is_empty() {
                    p { class: "mt-3 text-ui text-ink-soft", "No sessions yet." }
                    p { class: "mt-1 text-ui text-ink-soft",
                        "Start one to explore and develop your ideas."
                    }
                    NewSessionLink { class: "mt-6" }
                } else {
                    div { class: "mt-6 flex justify-start",
                        NewSessionLink { class: "" }
                    }
                    ul { class: "mt-4 flex flex-col gap-3",
                        for session in PLACEHOLDER_SESSIONS.iter() {
                            li { key: "{session.id}",
                                Link {
                                    to: Route::Session { id: session.id.to_string() },
                                    class: "block rounded-DEFAULT border border-rule bg-surface-card p-4 transition-colors hover:bg-surface-raised",
                                    div { class: "grid grid-cols-1 gap-3 sm:grid-cols-[1fr_140px] sm:gap-4",
                                        // Left column — title / subtitle / last-active.
                                        div { class: "min-w-0",
                                            h2 { class: "truncate text-doc-h3 text-ink",
                                                {session.title}
                                            }
                                            p { class: "mt-1 truncate text-ui text-ink-soft",
                                                {session.subtitle}
                                            }
                                            p { class: "mt-1 text-ui-meta text-ink-faint",
                                                {session.last_active}
                                            }
                                        }
                                        // Right column — reserved slots for future
                                        // garnish (E3/E7/E8/E11). Empty now; the fixed
                                        // 140px track reserves width so adding content
                                        // later is additive, not a reflow.
                                        div { class: "hidden flex-col items-end justify-center gap-2 sm:flex",
                                            div { "data-slot": "status-slot", class: "h-3 w-full" }
                                            div { "data-slot": "garnish-slot", class: "h-3 w-full" }
                                            div { "data-slot": "cost-slot", class: "h-3 w-full" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Calm, factual live region for assistive tech. `format!` is
                // required here — a plain string literal inside this
                // `if`/`else` Rust-expression block is NOT an rsx template
                // text position, so `{PLACEHOLDER_SESSIONS.len()}` would
                // never interpolate (review fix, Story 1.7b: verified via SSR
                // probe that it previously rendered the literal braces).
                div { aria_live: "polite", class: "sr-only",
                    {if empty || PLACEHOLDER_SESSIONS.is_empty() {
                        "No sessions available.".to_string()
                    } else {
                        format!("{} sessions available.", PLACEHOLDER_SESSIONS.len())
                    }}
                }
            }
        }
    }
}

/// The "New session" affordance. A placeholder link (no backend action): it
/// navigates to the `/session/new` workspace placeholder through the
/// type-safe `Route` enum (review fix, Story 1.7b: previously a raw `<a
/// href>` with a dead `type="button"` attribute). Styled with the `trust`
/// token, top-of-list / left-aligned (not a FAB).
#[component]
fn NewSessionLink(class: String) -> Element {
    rsx! {
        Link {
            to: Route::Session { id: "new".to_string() },
            class: "inline-block rounded-DEFAULT bg-trust px-4 py-2 text-ui font-semibold text-surface-base hover:opacity-90 {class}",
            title: "Create a new session",
            "+ New session"
        }
    }
}
