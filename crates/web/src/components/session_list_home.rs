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

use crate::components::command_palette::{Command, CommandRegistry};
use crate::routes::{import_artifact, Route};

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
    let registry = use_context::<CommandRegistry>();
    let mut show_import_dialog = use_signal(|| false);
    let import_path = use_signal(String::default);
    let mut import_error = use_signal(Option::default);

    let open_import_dialog = use_callback(move |()| {
        show_import_dialog.set(true);
    });
    let close_import_dialog = use_callback(move |()| {
        show_import_dialog.set(false);
        import_error.set(None);
    });

    registry.register(Command {
        id: "import-artifact",
        shortcut: "i",
        label: "Import BMAD artifact",
        action: open_import_dialog,
        disabled: use_signal(|| false),
    });

    use_drop(move || {
        registry.deregister("import-artifact");
    });

    rsx! {
        main {
            class: "flex-1 overflow-auto bg-surface-page font-ui text-ink",
            div { class: "mx-auto w-full max-w-3xl px-4 py-8",
                h1 {
                    class: "text-display text-ink",
                    tabindex: "-1",
                    autofocus: true,
                    "Sessions"
                }

                if empty || PLACEHOLDER_SESSIONS.is_empty() {
                    p { class: "mt-3 text-ui text-ink-soft", "No sessions yet." }
                    p { class: "mt-1 text-ui text-ink-soft",
                        "Import a BMAD artifact to start exploring and developing ideas."
                    }
                    NewSessionLink { class: "mt-6", onclick: open_import_dialog }
                } else {
                    div { class: "mt-6 flex justify-start",
                        NewSessionLink { class: "", onclick: open_import_dialog }
                    }
                    ul { class: "mt-4 flex flex-col gap-3",
                        for session in PLACEHOLDER_SESSIONS.iter() {
                            li { key: "{session.id}",
                                Link {
                                    to: Route::Session { id: session.id.to_string() },
                                    class: "block rounded-DEFAULT border border-rule bg-surface-card p-4 transition-colors hover:bg-surface-raised",
                                    div { class: "grid grid-cols-1 gap-3 sm:grid-cols-[1fr_140px] sm:gap-4",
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

                div { aria_live: "polite", class: "sr-only",
                    {if empty || PLACEHOLDER_SESSIONS.is_empty() {
                        "No sessions available.".to_string()
                    } else {
                        format!("{} sessions available.", PLACEHOLDER_SESSIONS.len())
                    }}
                }
            }

            if show_import_dialog() {
                ImportDialog {
                    path: import_path,
                    error: import_error,
                    on_close: close_import_dialog,
                    on_import: move |path: String| {
                        spawn(async move {
                            match import_artifact(path).await {
                                Ok(result) => {
                                    navigator().push(Route::Session { id: result.artifact_id });
                                }
                                Err(e) => {
                                    import_error.set(Some(e.to_string()));
                                }
                            }
                        });
                    },
                }
            }
        }
    }
}

/// The primary action on the home page now triggers the import flow (Story 1.8).
/// The previous placeholder `/session/new` route is retired; artifact IDs are
/// UUIDs, so there is no collision with the string "new".
#[component]
fn NewSessionLink(class: String, onclick: Callback<()>) -> Element {
    rsx! {
        button {
            r#type: "button",
            class: "inline-block rounded-DEFAULT bg-trust px-4 py-2 text-ui font-semibold text-surface-base hover:opacity-90 {class}",
            title: "Import a BMAD artifact",
            onclick: move |_| onclick.call(()),
            "+ Import artifact"
        }
    }
}

/// Modal dialog for entering a server-side file path to import.
#[component]
fn ImportDialog(
    path: Signal<String>,
    error: Signal<Option<String>>,
    on_close: Callback<()>,
    on_import: Callback<String>,
) -> Element {
    let do_import = move |_| {
        let p = path();
        if p.trim().is_empty() {
            error.set(Some("File path is required.".to_string()));
            return;
        }
        on_import.call(p);
    };

    rsx! {
        div {
            role: "dialog",
            aria_modal: "true",
            aria_label: "Import BMAD artifact",
            class: "fixed inset-0 z-50 flex items-center justify-center bg-ink/40 p-4",
            onclick: move |_| on_close.call(()),
            div {
                class: "w-full max-w-md rounded-DEFAULT border border-rule bg-surface-raised p-6 shadow-lg",
                onclick: move |evt: Event<MouseData>| evt.stop_propagation(),
                h2 { class: "text-doc-h3 text-ink", "Import BMAD artifact" }
                p { class: "mt-2 text-ui text-ink-soft",
                    "Enter the server-side path to a BMAD markdown file."
                }
                input {
                    r#type: "text",
                    value: "{path}",
                    placeholder: "/home/user/docs/my-bmad-output.md",
                    class: "mt-4 w-full rounded-DEFAULT border border-rule bg-surface-base p-2 text-ui text-ink",
                    oninput: move |evt: Event<FormData>| path.set(evt.value().clone()),
                }
                if let Some(err) = error() {
                    p { class: "mt-2 text-ui text-error", "{err}" }
                }
                div { class: "mt-4 flex justify-end gap-3",
                    button {
                        r#type: "button",
                        class: "rounded-DEFAULT px-4 py-2 text-ui text-ink-soft hover:text-ink",
                        onclick: move |_| on_close.call(()),
                        "Cancel"
                    }
                    button {
                        r#type: "button",
                        class: "rounded-DEFAULT bg-trust px-4 py-2 text-ui font-semibold text-surface-base hover:opacity-90",
                        onclick: do_import,
                        "Import"
                    }
                }
            }
        }
    }
}
