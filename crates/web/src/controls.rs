//! Shared controls of the experience contract: action-control, input-control
//! and feedback-message (DESIGN.md components, EXPERIENCE.md action/input/
//! feedback). They render DESIGN component classes only and carry the
//! accessibility floor (visible label, described-by links, 44px targets,
//! visible focus) so a screen cannot forget it.

use dioxus::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Primary,
    Secondary,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Success,
    Info,
    Warning,
    Error,
}

/// The ids of the present parts as one `aria-describedby` value.
fn join_ids<const N: usize>(ids: [Option<String>; N]) -> Option<String> {
    let ids: Vec<String> = ids.into_iter().flatten().collect();
    (!ids.is_empty()).then(|| ids.join(" "))
}

/// A button. `busy` disables it (no double run) and shows `busy_label`;
/// `blocked_reason` keeps it focusable (`aria-disabled`, click ignored) and
/// states the reason in adjacent text linked by `aria-describedby`.
#[component]
pub fn ActionControl(
    id: String,
    label: String,
    kind: ActionKind,
    #[props(default)] submit: bool,
    #[props(default)] busy_label: Option<String>,
    #[props(default)] busy: bool,
    #[props(default)] blocked_reason: Option<String>,
    #[props(default)] described_by: Option<String>,
    #[props(default)] expanded: Option<bool>,
    #[props(default)] controls: Option<String>,
    #[props(default)] lang: Option<&'static str>,
    #[props(default)] onclick: Option<EventHandler<MouseEvent>>,
    #[props(default)] onmounted: Option<EventHandler<MountedEvent>>,
) -> Element {
    let blocked = blocked_reason.is_some();
    let text = match (busy, busy_label) {
        (true, Some(busy_label)) => busy_label,
        _ => label,
    };
    let describedby = join_ids([
        blocked_reason.as_ref().map(|_| format!("{id}-reason")),
        described_by,
    ]);
    rsx! {
        button {
            id: "{id}",
            "data-component": "action-control",
            r#type: if submit { "submit" } else { "button" },
            class: match (kind, blocked) {
                (_, true) => "action-control action-control--blocked",
                (ActionKind::Primary, false) => "action-control",
                (ActionKind::Secondary, false) => "action-control action-control--secondary",
                (ActionKind::Danger, false) => "action-control action-control--danger",
            },
            disabled: busy,
            "aria-busy": if busy { "true" },
            "aria-disabled": if blocked { "true" },
            "aria-describedby": describedby,
            "aria-expanded": expanded.map(|open| if open { "true" } else { "false" }),
            "aria-controls": controls,
            lang,
            onmounted: move |event| {
                if let Some(handler) = onmounted {
                    handler.call(event);
                }
            },
            onclick: move |event| {
                if blocked || busy {
                    event.prevent_default();
                    return;
                }
                if let Some(handler) = onclick {
                    handler.call(event);
                }
            },
            "{text}"
        }
        if let Some(reason) = blocked_reason {
            p { id: "{id}-reason", class: "action-reason", "{reason}" }
        }
    }
}

/// A labelled single-line or multi-line input. The label is a real `label`
/// (never a placeholder); hint and error are linked by `aria-describedby`.
/// With `value` the input is controlled; without it the form submits it by
/// `name`. `onmounted` hands the field to the screen for focus management.
#[component]
pub fn InputControl(
    id: String,
    label: String,
    #[props(default)] multiline: bool,
    #[props(default)] value: Option<String>,
    #[props(default)] name: Option<&'static str>,
    #[props(default)] input_type: Option<&'static str>,
    #[props(default)] autocomplete: Option<&'static str>,
    #[props(default)] required: bool,
    #[props(default)] disabled: bool,
    #[props(default)] hint: Option<String>,
    #[props(default)] error: Option<String>,
    #[props(default)] oninput: Option<EventHandler<FormEvent>>,
    #[props(default)] onmounted: Option<EventHandler<MountedEvent>>,
) -> Element {
    let describedby = join_ids([
        hint.as_ref().map(|_| format!("{id}-hint")),
        error.as_ref().map(|_| format!("{id}-error")),
    ]);
    let invalid = error.is_some();
    let kind = input_type.unwrap_or("text");
    rsx! {
        div { class: "input-control", "data-component": "input-control",
            label { r#for: "{id}", class: "input-control__label", "{label}" }
            if multiline {
                textarea {
                    id: "{id}",
                    class: "input-control__field",
                    name,
                    value,
                    required,
                    disabled,
                    autocomplete,
                    "aria-describedby": describedby.clone(),
                    "aria-invalid": if invalid { "true" },
                    onmounted: move |event| {
                        if let Some(handler) = onmounted {
                            handler.call(event);
                        }
                    },
                    oninput: move |event| {
                        if let Some(handler) = oninput {
                            handler.call(event);
                        }
                    },
                }
            } else {
                input {
                    id: "{id}",
                    class: "input-control__field",
                    r#type: kind,
                    name,
                    value,
                    required,
                    disabled,
                    autocomplete,
                    "aria-describedby": describedby,
                    "aria-invalid": if invalid { "true" },
                    onmounted: move |event| {
                        if let Some(handler) = onmounted {
                            handler.call(event);
                        }
                    },
                    oninput: move |event| {
                        if let Some(handler) = oninput {
                            handler.call(event);
                        }
                    },
                }
            }
            if let Some(hint) = hint {
                p { id: "{id}-hint", class: "input-control__hint", "{hint}" }
            }
            if let Some(error) = error {
                p { id: "{id}-error", class: "input-control__error", "{error}" }
            }
        }
    }
}

/// A status sentence. Success and info are polite `status`; warning and error
/// are `alert`. The symbol is decorative (`aria-hidden`); the text carries the
/// meaning, so colour is never the only signal.
#[component]
pub fn FeedbackMessage(id: String, tone: Tone, text: String) -> Element {
    let (role, symbol) = match tone {
        Tone::Success => ("status", "✓"),
        Tone::Info => ("status", "i"),
        Tone::Warning => ("alert", "!"),
        Tone::Error => ("alert", "✕"),
    };
    rsx! {
        p {
            id: "{id}",
            "data-component": "feedback-message",
            role,
            class: match tone {
                Tone::Success => "feedback-message feedback-message--success",
                Tone::Info => "feedback-message feedback-message--info",
                Tone::Warning => "feedback-message feedback-message--warning",
                Tone::Error => "feedback-message feedback-message--error",
            },
            span { "aria-hidden": "true", class: "feedback-message__symbol", "{symbol}" }
            span { "{text}" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render_root(root: fn() -> Element) -> String {
        let mut vdom = VirtualDom::new(root);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn render<P: Clone + 'static>(root: fn(P) -> Element, props: P) -> String {
        let mut vdom = VirtualDom::new_with_props(root, props);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[component]
    fn Plain() -> Element {
        rsx! {
            ActionControl { id: "go", label: "Go", kind: ActionKind::Primary }
        }
    }

    #[component]
    fn Submit() -> Element {
        rsx! {
            ActionControl {
                id: "save",
                label: "Save",
                kind: ActionKind::Secondary,
                submit: true,
                lang: "ko",
            }
        }
    }

    #[component]
    fn Busy() -> Element {
        rsx! {
            ActionControl {
                id: "save",
                label: "Save",
                kind: ActionKind::Primary,
                busy: true,
                busy_label: "Saving…".to_string(),
            }
        }
    }

    #[component]
    fn Blocked() -> Element {
        rsx! {
            ActionControl {
                id: "send",
                label: "Send",
                kind: ActionKind::Danger,
                blocked_reason: "Fill in the title first.".to_string(),
                described_by: "other-note".to_string(),
            }
        }
    }

    #[component]
    fn Toggle() -> Element {
        rsx! {
            ActionControl {
                id: "open",
                label: "Open",
                kind: ActionKind::Primary,
                expanded: false,
                controls: "panel".to_string(),
            }
        }
    }

    #[test]
    fn action_control_renders_label_type_and_component_name() {
        let html = render_root(Plain);
        assert!(html.contains("data-component=\"action-control\""), "{html}");
        assert!(html.contains("type=\"button\""), "{html}");
        assert!(html.contains(">Go</button>"), "{html}");
        assert!(html.contains("class=\"action-control\""), "{html}");
        assert!(!html.contains("aria-busy"), "{html}");
        assert!(!html.contains("aria-disabled"), "{html}");
        assert!(!html.contains("aria-expanded"), "{html}");

        let html = render_root(Submit);
        assert!(html.contains("type=\"submit\""), "{html}");
        assert!(html.contains("action-control--secondary"), "{html}");
        assert!(html.contains("lang=\"ko\""), "{html}");
    }

    #[test]
    fn busy_action_shows_the_busy_label_and_cannot_run_twice() {
        let html = render_root(Busy);
        assert!(html.contains("aria-busy=\"true\""), "{html}");
        assert!(html.contains("disabled"), "{html}");
        assert!(html.contains(">Saving…</button>"), "{html}");
        assert!(!html.contains(">Save</button>"), "{html}");
    }

    #[test]
    fn blocked_action_stays_focusable_and_links_its_reason() {
        let html = render_root(Blocked);
        assert!(html.contains("aria-disabled=\"true\""), "{html}");
        assert!(html.contains("action-control--blocked"), "{html}");
        assert!(
            html.contains("aria-describedby=\"send-reason other-note\""),
            "{html}"
        );
        assert!(
            html.contains(
                "<p id=\"send-reason\" class=\"action-reason\">Fill in the title first.</p>"
            ),
            "{html}"
        );
        // Focusable: not natively disabled.
        assert!(!html.contains(" disabled"), "{html}");
    }

    #[test]
    fn expandable_action_reports_state_and_target() {
        let html = render_root(Toggle);
        assert!(html.contains("aria-expanded=\"false\""), "{html}");
        assert!(html.contains("aria-controls=\"panel\""), "{html}");
    }

    #[component]
    fn Field(error: bool, hint: bool, multiline: bool) -> Element {
        rsx! {
            InputControl {
                id: "title",
                label: "Title",
                multiline,
                name: "title",
                hint: if hint { Some("Keep it short.".to_string()) } else { None },
                error: if error { Some("Required.".to_string()) } else { None },
            }
        }
    }

    #[test]
    fn input_control_links_label_hint_and_error() {
        let html = render(
            Field,
            FieldProps {
                error: true,
                hint: true,
                multiline: false,
            },
        );
        assert!(html.contains("data-component=\"input-control\""), "{html}");
        assert!(html.contains("<label for=\"title\""), "{html}");
        assert!(
            html.contains("aria-describedby=\"title-hint title-error\""),
            "{html}"
        );
        assert!(html.contains("aria-invalid=\"true\""), "{html}");
        assert!(html.contains("id=\"title-hint\""), "{html}");
        assert!(html.contains("id=\"title-error\""), "{html}");
        assert!(!html.contains("placeholder"), "{html}");

        let html = render(
            Field,
            FieldProps {
                error: false,
                hint: false,
                multiline: false,
            },
        );
        assert!(!html.contains("aria-describedby"), "{html}");
        assert!(!html.contains("aria-invalid"), "{html}");

        let html = render(
            Field,
            FieldProps {
                error: false,
                hint: true,
                multiline: true,
            },
        );
        assert!(html.contains("<textarea"), "{html}");
        assert!(html.contains("aria-describedby=\"title-hint\""), "{html}");
        assert!(!html.contains("aria-invalid"), "{html}");
    }

    #[component]
    fn Message(tone: Tone) -> Element {
        rsx! { FeedbackMessage { id: "note", tone, text: "Done.".to_string() } }
    }

    #[test]
    fn feedback_message_role_follows_the_tone() {
        for (tone, role) in [
            (Tone::Success, "status"),
            (Tone::Info, "status"),
            (Tone::Warning, "alert"),
            (Tone::Error, "alert"),
        ] {
            let html = render(Message, MessageProps { tone });
            assert!(
                html.contains("data-component=\"feedback-message\""),
                "{html}"
            );
            assert!(
                html.contains(&format!("role=\"{role}\"")),
                "{tone:?}: {html}"
            );
            assert!(html.contains("aria-hidden=\"true\""), "{html}");
            assert!(html.contains("<span>Done.</span>"), "{html}");
        }
    }
}
