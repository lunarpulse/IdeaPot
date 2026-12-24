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
/// states the reason in adjacent text linked by `aria-describedby`. `blocked`
/// is the same state when the reason is already said by an element the
/// control is `described_by` (no second sentence is drawn).
/// `pressed` makes it a toggle button (`aria-pressed`).
/// `steady` keeps one box for both labels (a control whose busy label stands
/// above a progress line): the button carries both labels as
/// `data-idle-label` and `data-busy-label`, which the stylesheet lays out,
/// unseen and unnamed, in the same grid cell as the shown label, so the box
/// is the larger label's whichever is shown; the shown label alone is its
/// text and accessible name.
/// An empty `id` omits the attribute; existing named controls keep their ids.
///
/// The simple view (read-only, see `work_mode`) draws no action control — the
/// button and its reason sentence are not drawn — unless the control
/// `stays_in_simple`: reading, moving, changing the view, and the mode switch
/// itself. A control that records, or prepares, opens or confirms a step that
/// records, never stays (the default: a forgotten write button hides itself).
#[component]
pub fn ActionControl(
    id: String,
    label: String,
    kind: ActionKind,
    #[props(default)] submit: bool,
    #[props(default)] busy_label: Option<String>,
    #[props(default)] busy: bool,
    #[props(default)] blocked: bool,
    #[props(default)] blocked_reason: Option<String>,
    #[props(default)] described_by: Option<String>,
    #[props(default)] expanded: Option<bool>,
    #[props(default)] controls: Option<String>,
    #[props(default)] pressed: Option<bool>,
    #[props(default)] lang: Option<&'static str>,
    /// What assistive technology names the button when that must say more than
    /// the visible label; it begins with the visible label.
    #[props(default)]
    accessible_name: Option<String>,
    #[props(default)] stays_in_simple: bool,
    #[props(default)] steady: bool,
    #[props(default)] onclick: Option<EventHandler<MouseEvent>>,
    /// Called instead of `onclick` for a press on a blocked (not busy)
    /// control, which `onclick` never receives.
    #[props(default)]
    onblocked: Option<EventHandler<MouseEvent>>,
    #[props(default)] onmounted: Option<EventHandler<MountedEvent>>,
) -> Element {
    let simple = crate::work_mode::use_simple_view();
    if simple && !stays_in_simple {
        return rsx! {};
    }
    let blocked = blocked || blocked_reason.is_some();
    let labels = steady.then(|| {
        let busy = busy_label.clone().unwrap_or_else(|| label.clone());
        (label.clone(), busy)
    });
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
            id: (!id.is_empty()).then_some(id.as_str()),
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
            "aria-pressed": pressed.map(|on| if on { "true" } else { "false" }),
            "aria-label": accessible_name,
            lang,
            "data-idle-label": labels.as_ref().map(|(idle, _)| idle.clone()),
            "data-busy-label": labels.as_ref().map(|(_, working)| working.clone()),
            onmounted: move |event| {
                if let Some(handler) = onmounted {
                    handler.call(event);
                }
            },
            onclick: move |event| {
                if blocked || busy {
                    event.prevent_default();
                    if let (true, false, Some(handler)) = (blocked, busy, onblocked) {
                        handler.call(event);
                    }
                    return;
                }
                if let Some(handler) = onclick {
                    handler.call(event);
                }
            },
            if labels.is_some() {
                span { class: "action-control__text", "{text}" }
            } else {
                "{text}"
            }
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
    /// What assistive technology names the field when that must say more than
    /// the visible label (which stays the visible text and starts the name).
    #[props(default)]
    accessible_name: Option<String>,
    #[props(default)] required: bool,
    #[props(default)] disabled: bool,
    /// A single-line value the member may read but not change (it stays
    /// focusable and is submitted).
    #[props(default)]
    readonly: bool,
    #[props(default)] hint: Option<String>,
    #[props(default)] error: Option<String>,
    /// A sentence outside the control that also describes it (the external
    /// provider notice of the private question), named after the hint.
    #[props(default)]
    described_by: Option<String>,
    #[props(default)] oninput: Option<EventHandler<FormEvent>>,
    #[props(default)] onmounted: Option<EventHandler<MountedEvent>>,
) -> Element {
    let describedby = join_ids([
        hint.as_ref().map(|_| format!("{id}-hint")),
        described_by,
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
                    "aria-label": accessible_name,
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
                    readonly,
                    autocomplete,
                    "aria-describedby": describedby,
                    "aria-label": accessible_name,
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

/// A labelled choice from a list, the same label, hint and error links as
/// [`InputControl`]. The first option (empty value) is the placeholder, so
/// nothing is chosen implicitly; `options` are `(value, label)`.
#[component]
pub fn SelectControl(
    id: String,
    label: String,
    options: Vec<(String, String)>,
    value: String,
    placeholder: String,
    #[props(default)] disabled: bool,
    #[props(default)] hint: Option<String>,
    #[props(default)] error: Option<String>,
    #[props(default)] onchange: Option<EventHandler<FormEvent>>,
    #[props(default)] onmounted: Option<EventHandler<MountedEvent>>,
) -> Element {
    let describedby = join_ids([
        hint.as_ref().map(|_| format!("{id}-hint")),
        error.as_ref().map(|_| format!("{id}-error")),
    ]);
    let invalid = error.is_some();
    rsx! {
        div { class: "input-control", "data-component": "input-control",
            label { r#for: "{id}", class: "input-control__label", "{label}" }
            select {
                id: "{id}",
                class: "input-control__field",
                disabled,
                value: "{value}",
                "aria-describedby": describedby,
                "aria-invalid": if invalid { "true" },
                onmounted: move |event| {
                    if let Some(handler) = onmounted {
                        handler.call(event);
                    }
                },
                onchange: move |event| {
                    if let Some(handler) = onchange {
                        handler.call(event);
                    }
                },
                option { value: "", selected: value.is_empty(), "{placeholder}" }
                for (option_value, option_label) in options {
                    option {
                        key: "{option_value}",
                        value: "{option_value}",
                        selected: option_value == value,
                        "{option_label}"
                    }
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

/// A labelled set of checkboxes (`CheckOption` children) with one hint and one
/// error for the group. With an error it is `aria-invalid` and programmatically
/// focusable: its first input, or the group itself when it has none, is the
/// focus target.
#[component]
pub fn ChoiceGroup(
    id: String,
    legend: String,
    #[props(default)] hint: Option<String>,
    #[props(default)] error: Option<String>,
    children: Element,
) -> Element {
    let describedby = join_ids([
        hint.as_ref().map(|_| format!("{id}-hint")),
        error.as_ref().map(|_| format!("{id}-error")),
    ]);
    let invalid = error.is_some();
    rsx! {
        fieldset {
            id: "{id}",
            class: "choice-group",
            "data-component": "input-control",
            "aria-describedby": describedby,
            "aria-invalid": if invalid { "true" },
            // With a problem the group can take the focus itself (an empty
            // group has no input to take it).
            tabindex: if invalid { "-1" },
            legend { class: "input-control__label", "{legend}" }
            if let Some(hint) = hint {
                p { id: "{id}-hint", class: "input-control__hint", "{hint}" }
            }
            {children}
            if let Some(error) = error {
                p { id: "{id}-error", class: "input-control__error", "{error}" }
            }
        }
    }
}

/// One checkbox of a [`ChoiceGroup`]: the label wraps the input, so the whole
/// row is the target. A checkbox that is a field of its own (a confirmation)
/// carries its own `error`: it is then `aria-invalid` and described by it.
#[component]
pub fn CheckOption(
    id: String,
    label: String,
    checked: bool,
    /// The control's own accessible name, where the visible label alone does
    /// not say which of several alike it belongs to.
    #[props(default)]
    aria_label: Option<String>,
    #[props(default)] disabled: bool,
    #[props(default)] error: Option<String>,
    #[props(default)] onchange: Option<EventHandler<FormEvent>>,
) -> Element {
    let invalid = error.is_some();
    rsx! {
        label { class: "choice-group__option", r#for: "{id}",
            input {
                id: "{id}",
                class: "choice-group__check",
                r#type: "checkbox",
                "aria-label": aria_label,
                "aria-describedby": error.as_ref().map(|_| format!("{id}-error")),
                "aria-invalid": if invalid { "true" },
                disabled,
                checked,
                onchange: move |event| {
                    if let Some(handler) = onchange {
                        handler.call(event);
                    }
                },
            }
            "{label}"
        }
        if let Some(error) = &error {
            p { id: "{id}-error", class: "input-control__error", "{error}" }
        }
    }
}

/// One radio of a [`ChoiceGroup`] (the group names the question, `name` ties
/// the options together so one is chosen): the label wraps the input, so the
/// whole row is the target.
#[component]
pub fn RadioOption(
    id: String,
    name: String,
    value: String,
    label: String,
    checked: bool,
    /// The control's own accessible name, where the visible label alone does
    /// not say which of several alike it belongs to.
    #[props(default)]
    aria_label: Option<String>,
    /// The id of the element that describes the option (a reason beside it).
    #[props(default)]
    describedby: Option<String>,
    #[props(default)] disabled: bool,
    #[props(default)] onchange: Option<EventHandler<FormEvent>>,
) -> Element {
    rsx! {
        label { class: "choice-group__option", r#for: "{id}",
            input {
                id: "{id}",
                class: "choice-group__radio",
                r#type: "radio",
                name: "{name}",
                value: "{value}",
                "aria-label": aria_label,
                "aria-describedby": describedby,
                disabled,
                checked,
                onchange: move |event| {
                    if let Some(handler) = onchange {
                        handler.call(event);
                    }
                },
            }
            "{label}"
        }
    }
}

/// A labelled file input shaped like [`InputControl`] (label, hint and error
/// linked by `aria-describedby`). A file input's value cannot be set, so a
/// draft that dropped the chosen file empties the control by changing
/// `generation`, which remounts the control (its root carries the key).
#[component]
pub fn FileControl(
    id: String,
    label: String,
    accept: String,
    generation: u64,
    #[props(default)] hint: Option<String>,
    #[props(default)] error: Option<String>,
    #[props(default)] disabled: bool,
    #[props(default)] onchange: Option<EventHandler<FormEvent>>,
) -> Element {
    let describedby = join_ids([
        hint.as_ref().map(|_| format!("{id}-hint")),
        error.as_ref().map(|_| format!("{id}-error")),
    ]);
    let invalid = error.is_some();
    rsx! {
        // A key only remounts inside a list (the diff of a single node never
        // compares keys, and a template honours only its first root's), so the
        // control is the one keyed item of a one-item loop.
        for generation in [generation] {
            div {
                key: "{id}-{generation}",
                class: "input-control",
                "data-component": "input-control",
                label { r#for: "{id}", class: "input-control__label", "{label}" }
                input {
                    id: "{id}",
                    class: "input-control__field",
                    r#type: "file",
                    accept: accept.clone(),
                    disabled,
                    "aria-describedby": describedby.clone(),
                    "aria-invalid": if invalid { "true" },
                    onchange: move |event| {
                        if let Some(handler) = onchange {
                            handler.call(event);
                        }
                    },
                }
                if let Some(hint) = hint.clone() {
                    p { id: "{id}-hint", class: "input-control__hint", "{hint}" }
                }
                if let Some(error) = error.clone() {
                    p { id: "{id}-error", class: "input-control__error", "{error}" }
                }
            }
        }
    }
}

/// A status sentence. Success and info are polite `status`; warning and error
/// are `alert`. The symbol is drawn by the stylesheet (a `::before` with an
/// empty alternative text), so it is neither part of the element's text nor
/// announced; the text carries the meaning, so colour is never the only signal.
/// `focusable` lets a script move the focus to the message (`tabindex="-1"`):
/// the outcome of an action whose button goes away with it.
#[component]
pub fn FeedbackMessage(
    id: String,
    tone: Tone,
    text: String,
    #[props(default)] focusable: bool,
) -> Element {
    let role = match tone {
        Tone::Success | Tone::Info => "status",
        Tone::Warning | Tone::Error => "alert",
    };
    rsx! {
        p {
            id: "{id}",
            "data-component": "feedback-message",
            role,
            tabindex: if focusable { "-1" },
            class: match tone {
                Tone::Success => "feedback-message feedback-message--success",
                Tone::Info => "feedback-message feedback-message--info",
                Tone::Warning => "feedback-message feedback-message--warning",
                Tone::Error => "feedback-message feedback-message--error",
            },
            span { "{text}" }
        }
    }
}

/// A native `details` disclosure (DESIGN detail-disclosure). The summary
/// carries a decorative direction symbol (`aria-hidden`; the stylesheet
/// turns it when open) and the optional `note`, a sentence that stays visible
/// while the details are closed (an access limit, say). `p` is not allowed in
/// `summary`, so the note is a block `span` inside it.
#[component]
pub fn DetailDisclosure(
    id: String,
    summary: String,
    #[props(default)] note: Option<String>,
    children: Element,
) -> Element {
    #[cfg(test)]
    let expanded =
        try_use_context::<crate::test_support::ExpandedDisclosures>().is_some_and(|state| state.0);
    #[cfg(not(test))]
    let expanded = false;
    rsx! {
        details { id: "{id}", class: "detail-disclosure", "data-component": "detail-disclosure", open: expanded,
            summary { class: "detail-disclosure__summary",
                span { "aria-hidden": "true", class: "detail-disclosure__glyph", "▸" }
                span { class: "detail-disclosure__text", "{summary}" }
                if let Some(note) = note {
                    span { class: "detail-disclosure__note", "{note}" }
                }
            }
            div { class: "detail-disclosure__body", {children} }
        }
    }
}

/// "Nothing here yet" in one place: the sentence, then only the start
/// actions the viewer is allowed (`children`). A polite `status`, so it is
/// announced when a list empties.
#[component]
pub fn EmptyState(text: String, children: Element) -> Element {
    rsx! {
        div { class: "empty-state", "data-component": "empty-state", role: "status",
            p { class: "empty-state__text", "{text}" }
            {children}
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

    #[test]
    fn action_control_omits_only_an_empty_identifier() {
        let named = render_root(Plain);
        assert!(named.contains("id=\"go\""), "{named}");
        let unnamed = render_root(|| {
            rsx! {
                ActionControl { id: "", label: "Read", kind: ActionKind::Secondary }
            }
        });
        assert!(
            unnamed.contains("data-component=\"action-control\""),
            "{unnamed}"
        );
        assert!(!unnamed.contains("id=\""), "{unnamed}");
    }

    #[derive(Clone, PartialEq, Props)]
    struct SteadyProps {
        steady: bool,
        busy: bool,
    }

    #[component]
    fn Steady(props: SteadyProps) -> Element {
        rsx! {
            ActionControl {
                id: "run",
                label: "Run check",
                kind: ActionKind::Primary,
                busy: props.busy,
                busy_label: "Working…".to_owned(),
                steady: props.steady,
            }
        }
    }

    /// S5 (14.2, below): a steady control carries both its labels for the
    /// stylesheet, idle and busy alike, and shows (names) the label of its
    /// state only; the stylesheet stacks both, unseen and unnamed, in the
    /// shown label's grid cell, so its box is the same in both states. A
    /// control that is not steady is drawn as before.
    #[test]
    fn a_steady_control_keeps_one_box_for_both_labels() {
        for (busy, shown) in [(false, "Run check"), (true, "Working…")] {
            let html = render(Steady, SteadyProps { steady: true, busy });
            assert!(
                html.contains(&format!(
                    "data-idle-label=\"Run check\" data-busy-label=\"Working…\"><span class=\"action-control__text\">{shown}</span></button>"
                )),
                "{html}"
            );
            assert_eq!(
                html.matches("Run check").count(),
                1 + usize::from(!busy),
                "{html}"
            );
            assert_eq!(
                html.matches("Working…").count(),
                1 + usize::from(busy),
                "{html}"
            );
            // Positive control: not steady, the label is the button's text.
            let plain = render(
                Steady,
                SteadyProps {
                    steady: false,
                    busy,
                },
            );
            assert!(plain.contains(&format!(">{shown}</button>")), "{plain}");
            assert!(!plain.contains("data-idle-label"), "{plain}");
            assert!(!plain.contains("action-control__text"), "{plain}");
        }
        let css = include_str!("../../../style/tailwind.css");
        let grid = css_rule(css, 0, "  .action-control[data-idle-label]");
        assert!(grid.contains("display: inline-grid;"), "{grid}");
        for (pseudo, attr) in [
            ("::before", "data-idle-label"),
            ("::after", "data-busy-label"),
        ] {
            let rule = css_rule(
                css,
                0,
                &format!("  .action-control[data-idle-label]{pseudo}"),
            );
            assert!(
                rule.contains(&format!("content: attr({attr}) / \"\";")),
                "unnamed: {rule}"
            );
        }
        let hidden = css
            .find("  .action-control[data-idle-label]::before,\n  .action-control[data-idle-label]::after {")
            .expect("both labels unseen");
        assert!(css[hidden..]
            .split('}')
            .next()
            .unwrap()
            .contains("visibility: hidden;"));
        let cell = css
            .find("  .action-control[data-idle-label]::before,\n  .action-control[data-idle-label]::after,\n  .action-control__text {")
            .expect("one cell");
        assert!(css[cell..]
            .split('}')
            .next()
            .unwrap()
            .contains("grid-area: 1 / 1;"));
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
            // The symbol is the stylesheet's (not text, not announced).
            assert!(!html.contains("aria-hidden"), "{html}");
            assert!(html.contains("<span>Done.</span>"), "{html}");
        }
    }

    #[component]
    fn Pressable(pressed: Option<bool>) -> Element {
        rsx! {
            ActionControl {
                id: "official",
                label: "Official view",
                kind: ActionKind::Secondary,
                pressed,
            }
        }
    }

    #[test]
    fn toggle_action_reports_pressed_state_only_when_it_is_a_toggle() {
        let html = render(
            Pressable,
            PressableProps {
                pressed: Some(true),
            },
        );
        assert!(html.contains("aria-pressed=\"true\""), "{html}");
        let html = render(
            Pressable,
            PressableProps {
                pressed: Some(false),
            },
        );
        assert!(html.contains("aria-pressed=\"false\""), "{html}");
        let html = render(Pressable, PressableProps { pressed: None });
        assert!(!html.contains("aria-pressed"), "{html}");
    }

    #[component]
    fn Disclosure(note: bool) -> Element {
        rsx! {
            DetailDisclosure {
                id: "claim-history-1",
                summary: "Review history",
                note: if note { Some("1 hidden item".to_string()) } else { None },
                p { "First review" }
            }
        }
    }

    /// The part of `html` between `open` and the first `close` after it.
    fn between<'a>(html: &'a str, open: &str, close: &str) -> &'a str {
        let start = html
            .find(open)
            .unwrap_or_else(|| panic!("no {open}: {html}"));
        let rest = &html[start..];
        let end = rest
            .find(close)
            .unwrap_or_else(|| panic!("no {close}: {html}"));
        &rest[..end]
    }

    #[test]
    fn detail_disclosure_names_itself_and_keeps_the_note_in_the_summary() {
        let html = render(Disclosure, DisclosureProps { note: true });
        assert!(html.starts_with("<details"), "{html}");
        assert!(html.contains("id=\"claim-history-1\""), "{html}");
        assert!(html.contains("class=\"detail-disclosure\""), "{html}");
        assert!(
            html.contains("data-component=\"detail-disclosure\""),
            "{html}"
        );
        let summary = between(&html, "<summary", "</summary>");
        assert!(
            summary.contains("class=\"detail-disclosure__summary\""),
            "{html}"
        );
        assert!(summary.contains(">Review history</span>"), "{html}");
        assert!(
            summary
                .contains("<span aria-hidden=\"true\" class=\"detail-disclosure__glyph\">▸</span>"),
            "{html}"
        );
        // The note stays visible while closed: inside the summary.
        assert!(
            summary.contains("class=\"detail-disclosure__note\">1 hidden item</span>"),
            "{html}"
        );
        // The details live in the body, after the summary.
        let body = between(&html, "<div class=\"detail-disclosure__body\"", "</div>");
        assert!(body.contains("<p>First review</p>"), "{html}");
        assert!(!summary.contains("First review"), "{html}");

        let html = render(Disclosure, DisclosureProps { note: false });
        assert!(!html.contains("detail-disclosure__note"), "{html}");
        assert!(html.contains(">Review history</span>"), "{html}");
    }

    #[component]
    fn Empty(start: bool) -> Element {
        rsx! {
            EmptyState { text: "None yet",
                if start {
                    button { "Record a claim" }
                }
            }
        }
    }

    #[test]
    fn empty_state_says_so_and_offers_only_the_given_start_actions() {
        let html = render(Empty, EmptyProps { start: true });
        let root = between(&html, "<div", ">");
        assert!(root.contains("class=\"empty-state\""), "{html}");
        assert!(root.contains("data-component=\"empty-state\""), "{html}");
        assert!(root.contains("role=\"status\""), "{html}");
        assert!(
            html.contains(
                "<p class=\"empty-state__text\">None yet</p><button>Record a claim</button></div>"
            ),
            "{html}"
        );

        let html = render(Empty, EmptyProps { start: false });
        assert!(
            html.contains("<p class=\"empty-state__text\">None yet</p>"),
            "{html}"
        );
        assert!(!html.contains("<button"), "{html}");
    }

    #[component]
    fn Select(error: bool, hint: bool, value: String) -> Element {
        rsx! {
            SelectControl {
                id: "form",
                label: "Contribution form",
                options: vec![
                    ("Claim".to_string(), "Claim".to_string()),
                    ("Opinion".to_string(), "Opinion".to_string()),
                ],
                value,
                placeholder: "Choose explicitly",
                hint: if hint { Some("Pick one.".to_string()) } else { None },
                error: if error { Some("Choose a contribution form".to_string()) } else { None },
            }
        }
    }

    #[test]
    fn select_control_links_label_hint_and_error_and_selects_nothing_implicitly() {
        let html = render(
            Select,
            SelectProps {
                error: true,
                hint: true,
                value: String::new(),
            },
        );
        assert!(html.contains("data-component=\"input-control\""), "{html}");
        assert!(html.contains("<label for=\"form\""), "{html}");
        assert!(html.contains("<select"), "{html}");
        assert!(
            html.contains("aria-describedby=\"form-hint form-error\""),
            "{html}"
        );
        assert!(html.contains("aria-invalid=\"true\""), "{html}");
        assert!(html.contains("id=\"form-hint\""), "{html}");
        assert!(html.contains("id=\"form-error\""), "{html}");
        assert!(
            html.contains("<option value=\"\" selected=true>Choose explicitly</option>")
                || html.contains("<option value=\"\" selected>Choose explicitly</option>"),
            "{html}"
        );
        assert!(html.contains("value=\"Opinion\""), "{html}");

        let html = render(
            Select,
            SelectProps {
                error: false,
                hint: false,
                value: "Opinion".into(),
            },
        );
        assert!(!html.contains("aria-describedby"), "{html}");
        assert!(!html.contains("aria-invalid"), "{html}");
        let chosen = between(&html, "<option value=\"Opinion\"", "</option>");
        assert!(chosen.contains("selected"), "{html}");
        let placeholder = between(&html, "<option value=\"\"", "</option>");
        assert!(!placeholder.contains("selected"), "{html}");
    }

    #[component]
    fn Group(error: bool, hint: bool) -> Element {
        rsx! {
            ChoiceGroup {
                id: "evidence",
                legend: "Readable evidence",
                hint: if hint { Some("Check what applies.".to_string()) } else { None },
                error: if error { Some("A verified fact requires readable evidence".to_string()) } else { None },
                CheckOption { id: "evidence-memo", label: "Memo v3", checked: true }
                CheckOption { id: "evidence-note", label: "Note v1", checked: false }
            }
        }
    }

    #[test]
    fn choice_group_links_hint_and_error_and_labels_each_option() {
        let html = render(
            Group,
            GroupProps {
                error: true,
                hint: true,
            },
        );
        assert!(html.starts_with("<fieldset"), "{html}");
        assert!(html.contains("class=\"choice-group\""), "{html}");
        assert!(html.contains("data-component=\"input-control\""), "{html}");
        let group = between(&html, "<fieldset", ">");
        assert!(group.contains("aria-invalid=\"true\""), "{group}");
        assert!(group.contains("tabindex=\"-1\""), "{group}");
        assert!(
            html.contains("aria-describedby=\"evidence-hint evidence-error\""),
            "{html}"
        );
        assert!(
            html.contains("<legend class=\"input-control__label\">Readable evidence</legend>"),
            "{html}"
        );
        assert!(html.contains("id=\"evidence-hint\""), "{html}");
        assert!(
            html.contains("<p id=\"evidence-error\" class=\"input-control__error\">"),
            "{html}"
        );
        // Each option is a label wrapping its own checkbox.
        let first = between(&html, "<label class=\"choice-group__option\"", "</label>");
        assert!(first.contains("for=\"evidence-memo\""), "{html}");
        assert!(first.contains("id=\"evidence-memo\""), "{html}");
        assert!(first.contains("type=\"checkbox\""), "{html}");
        assert!(first.contains("choice-group__check"), "{html}");
        assert!(first.contains("checked"), "{html}");
        assert!(first.ends_with("Memo v3"), "{first}");

        let html = render(
            Group,
            GroupProps {
                error: false,
                hint: false,
            },
        );
        assert!(!html.contains("aria-describedby"), "{html}");
        assert!(!html.contains("aria-invalid"), "{html}");
        assert!(!html.contains("tabindex"), "{html}");
        assert!(!html.contains("input-control__error"), "{html}");
    }

    #[component]
    fn Radios(error: bool) -> Element {
        rsx! {
            ChoiceGroup {
                id: "material-input",
                legend: "Material input",
                error: if error { Some("Choose an input".to_string()) } else { None },
                RadioOption {
                    id: "material-input-file",
                    name: "material-input",
                    value: "File",
                    label: "File",
                    checked: true,
                }
                RadioOption {
                    id: "material-input-offline",
                    name: "material-input",
                    value: "Offline record",
                    label: "Offline record",
                    checked: false,
                }
            }
        }
    }

    #[test]
    fn a_radio_option_is_a_labelled_radio_in_its_group() {
        let html = render(Radios, RadiosProps { error: false });
        assert!(html.starts_with("<fieldset"), "{html}");
        assert!(
            html.contains("<legend class=\"input-control__label\">Material input</legend>"),
            "{html}"
        );
        // Each option is a label wrapping its own radio of the one group.
        let first = between(&html, "<label class=\"choice-group__option\"", "</label>");
        assert!(first.contains("for=\"material-input-file\""), "{html}");
        assert!(first.contains("id=\"material-input-file\""), "{html}");
        assert!(first.contains("type=\"radio\""), "{html}");
        assert!(first.contains("name=\"material-input\""), "{html}");
        assert!(first.contains("value=\"File\""), "{html}");
        assert!(first.contains("choice-group__radio"), "{html}");
        assert!(first.contains("checked"), "{html}");
        assert!(first.ends_with("File"), "{first}");
        // Only the chosen one is checked (positive control above).
        let second = between(
            &html[html.find("material-input-offline").expect("second") - 40..],
            "<input",
            ">",
        );
        assert!(second.contains("value=\"Offline record\""), "{html}");
        assert!(!second.contains("checked"), "{second}");
        assert!(!html.contains("aria-invalid"), "{html}");

        let html = render(Radios, RadiosProps { error: true });
        assert!(
            html.contains("aria-describedby=\"material-input-error\""),
            "{html}"
        );
    }

    #[component]
    fn DescribedRadios(described: bool) -> Element {
        rsx! {
            ChoiceGroup { id: "recipient", legend: "Recipient",
                RadioOption {
                    id: "recipient-1",
                    name: "recipient",
                    value: "1",
                    label: "tracer_observer",
                    checked: false,
                    describedby: described.then(|| "recipient-1-reason".to_owned()),
                    disabled: described,
                }
                p { id: "recipient-1-reason", "Related because: owner" }
            }
        }
    }

    #[test]
    fn a_radio_option_can_be_described_and_disabled() {
        let html = render(DescribedRadios, DescribedRadiosProps { described: true });
        let input = between(&html[html.find("<input").expect("input")..], "<input", ">");
        assert!(
            input.contains("aria-describedby=\"recipient-1-reason\""),
            "{html}"
        );
        assert!(input.contains("disabled"), "{html}");
        // Positive control: without them the radio is as it was.
        let html = render(DescribedRadios, DescribedRadiosProps { described: false });
        let input = between(&html[html.find("<input").expect("input")..], "<input", ">");
        assert!(!input.contains("aria-describedby"), "{html}");
        assert!(!input.contains("disabled"), "{html}");
    }

    #[component]
    fn Picker(error: bool, hint: bool, generation: u64) -> Element {
        rsx! {
            FileControl {
                id: "material-file",
                label: "Material file",
                accept: ".md,.pdf",
                generation,
                hint: if hint { Some("Choose a file.".to_string()) } else { None },
                error: if error { Some("Choose a .pdf file.".to_string()) } else { None },
            }
        }
    }

    #[test]
    fn a_file_control_links_its_error_and_accepts_only_its_types() {
        let html = render(
            Picker,
            PickerProps {
                error: true,
                hint: true,
                generation: 0,
            },
        );
        assert!(html.contains("data-component=\"input-control\""), "{html}");
        assert!(html.contains("<label for=\"material-file\""), "{html}");
        assert!(html.contains("type=\"file\""), "{html}");
        assert!(html.contains("accept=\".md,.pdf\""), "{html}");
        assert!(
            html.contains("aria-describedby=\"material-file-hint material-file-error\""),
            "{html}"
        );
        assert!(html.contains("aria-invalid=\"true\""), "{html}");
        assert!(html.contains("id=\"material-file-error\""), "{html}");

        // Positive control: without a problem nothing is linked or invalid.
        let html = render(
            Picker,
            PickerProps {
                error: false,
                hint: false,
                generation: 1,
            },
        );
        assert!(!html.contains("aria-describedby"), "{html}");
        assert!(!html.contains("aria-invalid"), "{html}");
        assert!(!html.contains("material-file-error"), "{html}");
    }

    type Signals = Option<(Signal<u64>, Signal<String>)>;

    #[derive(Clone)]
    struct Handles(std::rc::Rc<std::cell::RefCell<Signals>>);

    impl PartialEq for Handles {
        fn eq(&self, _: &Self) -> bool {
            true
        }
    }

    #[component]
    fn Generations(out: Handles) -> Element {
        let generation = use_signal(|| 0_u64);
        let label = use_signal(|| "Material file".to_string());
        *out.0.borrow_mut() = Some((generation, label));
        rsx! {
            FileControl {
                id: "material-file",
                label: label(),
                accept: ".md",
                generation: generation(),
            }
        }
    }

    /// The generation is what empties a file control (its value cannot be
    /// set): the input must be a new element, not the same one re-rendered.
    #[tokio::test(flavor = "current_thread")]
    async fn a_new_file_control_generation_creates_the_input_again() {
        use dioxus::core::{Mutation, ScopeId};
        let out = Handles(std::rc::Rc::new(std::cell::RefCell::new(None)));
        let mut vdom =
            VirtualDom::new_with_props(Generations, GenerationsProps { out: out.clone() });
        vdom.rebuild_to_vec();
        let (mut generation, mut label) = (*out.0.borrow()).expect("the handles");
        let created = |edits: &[Mutation]| {
            edits
                .iter()
                .filter(|edit| matches!(edit, Mutation::LoadTemplate { .. }))
                .count()
        };
        // Control: a change that is not a new generation updates in place.
        vdom.runtime()
            .in_scope(ScopeId::ROOT, || label.set("Another label".into()));
        vdom.wait_for_work().await;
        let in_place = vdom.render_immediate_to_vec();
        assert_eq!(created(&in_place.edits), 0, "{:?}", in_place.edits);
        // A new generation builds the control again, input included.
        vdom.runtime().in_scope(ScopeId::ROOT, || generation.set(1));
        vdom.wait_for_work().await;
        let remounted = vdom.render_immediate_to_vec();
        assert!(created(&remounted.edits) >= 1, "{:?}", remounted.edits);

        // And the same generation again does not.
        vdom.runtime()
            .in_scope(ScopeId::ROOT, || label.set("Third label".into()));
        vdom.wait_for_work().await;
        let again = vdom.render_immediate_to_vec();
        assert_eq!(created(&again.edits), 0, "{:?}", again.edits);
    }

    /// A checked radio or checkbox is filled with the primary colour, and its
    /// own `color` is what the text contrast of the control is measured
    /// from: it has to be the colour that is drawn on the fill.
    #[test]
    fn a_checked_choice_draws_its_mark_colour_on_its_fill() {
        let css = include_str!("../../../style/tailwind.css");
        let rule = |selector: &str| {
            let start = css.find(&format!("  {selector} {{")).expect(selector);
            let end = start + css[start..].find('}').expect("end");
            &css[start..end]
        };
        for kind in ["check", "radio"] {
            let checked = rule(&format!(".choice-group__{kind}:checked"));
            assert!(
                checked.contains("background-color: var(--ds-color-primary);")
                    && checked.contains("color: var(--ds-color-on-primary);"),
                "{kind}: {checked}"
            );
            // Unchecked, the ink is on the raised surface.
            let plain = rule(&format!(".choice-group__{kind}"));
            assert!(
                plain.contains("background-color: var(--ds-color-surface-raised);")
                    && plain.contains("color: var(--ds-color-ink-primary);"),
                "{kind}: {plain}"
            );
        }
        // The file selector button is drawn from tokens too.
        let button = rule(".input-control__field::file-selector-button");
        for token in [
            "--ds-color-ink-primary",
            "--ds-color-surface",
            "--ds-color-control-border",
        ] {
            assert!(button.contains(token), "{button}");
        }
    }

    /// The private panel keeps its token width beside the area and fills the
    /// column when it wraps below it: the container query that says "wrapped"
    /// is the width at which the flex line breaks (the area's compact width,
    /// the gap and the panel's width), and it overrides the side-by-side rule.
    #[test]
    fn a_stacked_panel_fills_the_column_and_a_side_by_side_one_keeps_its_width() {
        let css = include_str!("../../../style/tailwind.css");
        let token = |name: &str| -> u32 {
            let start = css.find(&format!("--{name}: ")).expect(name) + name.len() + 4;
            let value = &css[start..start + css[start..].find("px;").expect("px")];
            value.parse().expect(name)
        };
        let wraps_below = token("ds-space-breakpoint-compact")
            + token("ds-space-5")
            + token("ds-space-assistant-width");
        let query = css
            .find("@container (width < ")
            .expect("the stacked panel's container query");
        let rest = &css[query + "@container (width < ".len()..];
        let written: u32 = rest[..rest.find("px)").expect("px")]
            .parse()
            .expect("a width");
        assert_eq!(written, wraps_below, "the query is where the line breaks");
        // The query's rule fills the line; it comes after (and so overrides)
        // the side-by-side rule that keeps the token width.
        let block = &rest[..rest.find("\n  }\n").expect("the query ends")];
        assert!(block.contains("flex: 1 1 100%;"), "{block}");
        // It keeps the area's reading width and centering: the same cap and
        // margins `.screen-column` has, or the two would differ whenever the
        // frame is wider than the cap (1280px: 992px of frame, 960px area).
        let column = css.find("  .screen-column {").expect("the area's rule");
        let column = &css[column..column + css[column..].find("\n  }\n").expect("end")];
        for line in [
            "max-width: var(--ds-space-reading-max);",
            "margin-inline: auto;",
        ] {
            assert!(column.contains(line), "the area: {line}");
            assert!(block.contains(line), "the stacked panel: {line}");
        }
        let base = css
            .find("  .private-facilitator {")
            .expect("the panel's rule");
        assert!(
            css[base..query].contains("flex: 0 0 var(--ds-space-assistant-width);"),
            "the side by side width stays the token"
        );
        assert!(base < query, "the stacked rule overrides the base rule");
        // The frame is the container the query reads.
        let frame = css.find("  .topic-workspace {").expect("the frame's rule");
        assert!(
            css[frame..frame + 200].contains("container-type: inline-size;"),
            "{}",
            &css[frame..frame + 200]
        );
    }

    /// The written-out width of a CSS token (`--name: Npx;`).
    fn css_token(css: &str, name: &str) -> u32 {
        let start = css.find(&format!("--{name}: ")).expect(name) + name.len() + 4;
        let value = &css[start..start + css[start..].find("px;").expect("px")];
        value.parse().expect(name)
    }

    /// The declarations of the rule `selector` that starts at or after `from`.
    fn css_rule<'a>(css: &'a str, from: usize, selector: &str) -> &'a str {
        let start = from
            + css[from..]
                .find(&format!("{selector} {{"))
                .unwrap_or_else(|| panic!("{selector}"));
        &css[start..start + css[start..].find('}').expect("the rule ends")]
    }

    /// DESIGN Layout: with the panel open, the navigation folds first. The
    /// window width below which the open frame folds it is the navigation,
    /// the screen's two paddings, the area's compact width, the gap and the
    /// panel (1392px), and inside that query the navigation hides behind the
    /// toggle exactly as at compact width. The frame without the modifier
    /// keeps its navigation column.
    #[test]
    fn the_navigation_folds_first_when_the_open_panel_cannot_sit_beside_the_area() {
        let css = include_str!("../../../style/tailwind.css");
        let folds_below = css_token(css, "ds-space-navigation-width")
            + 2 * css_token(css, "ds-space-5")
            + css_token(css, "ds-space-breakpoint-compact")
            + css_token(css, "ds-space-5")
            + css_token(css, "ds-space-assistant-width");
        assert_eq!(folds_below, 1392);
        let modifier = css
            .find("    .app-frame--assistant-open .workspace-nav {")
            .expect("the open frame's rule");
        let query = css[..modifier]
            .rfind("@media (max-width: ")
            .expect("the open frame's media query");
        let rest = &css[query + "@media (max-width: ".len()..];
        let written = &rest[..rest.find("px)").expect("px")];
        assert_eq!(
            written,
            format!("{}.98", folds_below - 1),
            "the query is where the open panel no longer fits beside the area"
        );
        let block = &css[query..query + css[query..].find("\n  }\n").expect("the query ends")];
        assert!(
            !block.contains("    .app-frame--assistant-open {"),
            "{block}"
        );
        // The same fold as at compact width, rule for rule.
        let compact = css
            .find("@media (max-width: 719.98px) {\n    .app-frame {")
            .expect("the compact fold");
        let compact = &css[compact..compact + css[compact..].find("\n  }\n").expect("end")];
        for (open, plain) in [
            (
                ".app-frame--assistant-open .workspace-nav",
                ".workspace-nav",
            ),
            (
                ".app-frame--assistant-open .workspace-nav--open",
                ".workspace-nav--open",
            ),
            (".app-frame--assistant-open .nav-toggle", ".nav-toggle"),
        ] {
            let folded = css_rule(block, 0, &format!("    {open}"));
            let at_compact = css_rule(compact, 0, &format!("    {plain}"));
            let declarations = |rule: &str| -> Vec<String> {
                rule.lines()
                    .skip(1)
                    .map(|line| line.trim().to_owned())
                    .filter(|line| !line.is_empty())
                    .collect()
            };
            assert_eq!(declarations(folded), declarations(at_compact), "{open}");
        }
        assert!(
            css_rule(block, 0, "    .app-frame--assistant-open .workspace-nav")
                .contains("display: none;"),
            "{block}"
        );
        assert!(
            css_rule(block, 0, "    .app-frame--assistant-open .nav-toggle")
                .contains("display: flex;"),
            "{block}"
        );
        // Counter case: the frame without the modifier keeps the navigation
        // column, and the compact fold is where it was.
        assert!(
            css_rule(css, 0, "  .app-frame").contains(
                "grid-template-columns: var(--ds-space-navigation-width) minmax(0, 1fr);"
            ),
            "the base frame"
        );
        assert!(css[..query].contains("@media (max-width: 719.98px) {\n    .app-frame {"));
    }

    /// The panel is sticky in the screen's scroll box, below the header: it
    /// is capped at the screen's visible content box (the open frame's screen
    /// is a size container), never at the viewport's height.
    #[test]
    fn the_open_panel_is_never_taller_than_the_visible_screen() {
        let css = include_str!("../../../style/tailwind.css");
        let panel = css_rule(css, 0, "  .private-facilitator");
        assert!(!panel.contains("max-height: 100vh;"), "{panel}");
        assert!(panel.contains("max-height: 100cqb;"), "{panel}");
        assert!(panel.contains("position: sticky;"), "{panel}");
        let screen = css_rule(css, 0, "  .app-frame--assistant-open .app-main > .screen");
        assert!(screen.contains("container-type: size;"), "{screen}");
        // The screen is the scroll box the panel sticks in.
        assert!(
            css_rule(css, 0, "  .screen").contains("overflow: auto;"),
            "the screen scrolls"
        );
    }

    /// Beside the area the panel is capped at the visible screen; stacked
    /// below it (the container query that wraps it) the cap is lifted, so
    /// the screen scrolls through the panel and no scroll box is nested in
    /// it. The lift is in the stacked rule, after the capped one.
    #[test]
    fn a_stacked_panel_is_no_scroll_box_of_its_own() {
        let css = include_str!("../../../style/tailwind.css");
        let base = css
            .find("  .private-facilitator {")
            .expect("the panel's rule");
        assert!(
            css_rule(css, base, "  .private-facilitator").contains("max-height: 100cqb;"),
            "beside: capped"
        );
        let query = css
            .find("@container (width < ")
            .expect("the stacked panel's container query");
        assert!(base < query, "the stacked rule overrides the capped one");
        let block = &css[query..query + css[query..].find("\n  }\n").expect("the query ends")];
        let stacked = css_rule(block, 0, "    .private-facilitator");
        assert!(stacked.contains("max-height: none;"), "{stacked}");
        assert!(!stacked.contains("100cqb"), "{stacked}");
    }

    /// 12.33: the open frame's screen is a size container from 1392px up (the
    /// panel's cap reads it), but the fold below that is no grid with a
    /// flexible row any more: the folded frame is the page (a block that
    /// scrolls), and from the compact width up to 1392px the page block
    /// lifts the size container after the rule that sets it.
    #[test]
    fn the_folded_open_frame_is_the_page_and_no_sized_row() {
        let css = include_str!("../../../style/tailwind.css");
        let nav = css
            .find("    .app-frame--assistant-open .workspace-nav {")
            .expect("the open frame's navigation");
        let query = css[..nav]
            .rfind("@media (max-width: ")
            .expect("the open frame's media query");
        let block = &css[query..query + css[query..].find("\n  }\n").expect("the query ends")];
        assert!(!block.contains("grid-"), "{block}");
        assert!(
            !block.contains("    .app-frame--assistant-open {"),
            "{block}"
        );
        let sized = css
            .find("  .app-frame--assistant-open .app-main > .screen {")
            .expect("the open frame's screen");
        assert!(
            css_rule(
                css,
                sized,
                "  .app-frame--assistant-open .app-main > .screen"
            )
            .contains("container-type: size;"),
            "the open frame's screen"
        );
        let page = css
            .find("    .app-frame--assistant-open {\n      display: block;")
            .expect("the folded frame's page rule");
        assert!(sized < page, "the page block comes after the sized screen");
        let opener = css[..page].rfind("@media").expect("the page block's query");
        assert!(
            css[opener..page].starts_with("@media (min-width: 720px) and (max-width: 1391.98px) {"),
            "{}",
            &css[opener..page]
        );
    }

    /// The numbers a rule's spacing declarations (margins, paddings, gaps)
    /// write out themselves, outside their `var(--ds-…)` tokens (a bare `0`
    /// is not a size).
    fn written_spacing(rule: &str) -> Vec<String> {
        let mut rest = rule.to_owned();
        while let Some(start) = rest.find("var(") {
            let end = start + rest[start..].find(')').expect("the token closes");
            rest.replace_range(start..=end, " ");
        }
        rest.lines()
            .skip(1)
            .map(str::trim)
            .filter(|line| {
                ["margin", "padding", "gap", "row-gap", "column-gap"]
                    .iter()
                    .any(|name| line.starts_with(name))
            })
            .flat_map(|line| line.split([' ', ':', ';', '/', ',', '(', ')']))
            .filter(|word| word.starts_with(|c: char| c.is_ascii_digit()) && *word != "0")
            .map(str::to_owned)
            .collect()
    }

    /// G1b (12.25 S5): the header's bar is one wrapping row of the four
    /// groups, and the header spends one spacing step less than before
    /// (`space-4` → `space-3`; the freshness line one step less too); the
    /// bar's wrapped rows and its distance from the purpose take the small
    /// step and the content views keep only their inline padding (the
    /// group is its buttons' height), so two rows of controls keep the
    /// header near 200px on a laptop window. All in DESIGN tokens; no
    /// height cap, no forced line.
    #[test]
    fn the_header_bar_wraps_and_spends_one_step_less() {
        let css = include_str!("../../../style/tailwind.css");
        let bar = css_rule(css, 0, "  .context-header__bar");
        for declaration in [
            "display: flex;",
            "flex-wrap: wrap;",
            "gap: var(--ds-space-1) var(--ds-space-2);",
            "margin-top: var(--ds-space-1);",
        ] {
            assert!(bar.contains(declaration), "{declaration}: {bar}");
        }
        let header = css_rule(css, 0, "  .context-header");
        for declaration in [
            "margin: var(--ds-space-3) var(--ds-space-5) 0;",
            "padding: var(--ds-space-3);",
        ] {
            assert!(header.contains(declaration), "{declaration}: {header}");
        }
        assert!(!header.contains("--ds-space-4"), "{header}");
        let views = css_rule(css, 0, "  .context-views");
        assert!(views.contains("padding: 0 var(--ds-space-1);"), "{views}");
        let freshness = css_rule(css, 0, "  .freshness");
        assert!(freshness.contains("gap: var(--ds-space-2);"), "{freshness}");
        let meta = css_rule(css, 0, "  .context-header__meta");
        assert!(meta.contains("flex-wrap: wrap;"), "{meta}");
        for rule in [bar, header, views, freshness, meta] {
            assert!(written_spacing(rule).is_empty(), "{rule}");
            for capped in ["max-height", "nowrap", "overflow"] {
                assert!(!rule.contains(capped), "{capped}: {rule}");
            }
        }
        // Counter cases: the standalone work mode keeps its look, and the
        // scan finds a number a rule writes out.
        assert!(
            css_rule(css, 0, "  .work-mode").contains("gap: var(--ds-space-3);"),
            "the work mode"
        );
        assert_eq!(
            written_spacing("  .x {\n    padding: 6px var(--ds-space-1) 0;\n"),
            vec!["6px".to_owned()]
        );
    }

    /// S5 (12.25): while the open panel folds the navigation on a laptop
    /// window (from the compact width up to the fold), the toggle shares
    /// the header's first row: the content is two columns, the toggle in
    /// the first beside the header, the screen across the flexible second
    /// row; the toggle's top padding is the header's top margin, so the two
    /// tops align. The query's numbers are the tokens'. Below the compact
    /// width the toggle keeps its own row.
    #[test]
    fn the_folded_toggle_shares_the_headers_first_row() {
        let css = include_str!("../../../style/tailwind.css");
        let compact = css_token(css, "ds-space-breakpoint-compact");
        let folds_below = css_token(css, "ds-space-navigation-width")
            + 2 * css_token(css, "ds-space-5")
            + compact
            + css_token(css, "ds-space-5")
            + css_token(css, "ds-space-assistant-width");
        let opener = format!(
            "@media (min-width: {compact}px) and (max-width: {}.98px) {{",
            folds_below - 1
        );
        let query = css.find(&opener).unwrap_or_else(|| panic!("{opener}"));
        let block = &css[query..query + css[query..].find("\n  }\n").expect("the query ends")];
        let content = css_rule(block, 0, "    .app-frame--assistant-open > .app-content");
        for declaration in [
            "display: grid;",
            "grid-template-columns: auto minmax(0, 1fr);",
            "grid-template-rows: auto minmax(0, 1fr);",
        ] {
            assert!(content.contains(declaration), "{declaration}: {content}");
        }
        let toggle = css_rule(
            block,
            0,
            "    .app-frame--assistant-open .app-content > .nav-toggle",
        );
        for declaration in ["grid-row: 1;", "grid-column: 1;", "align-self: start;"] {
            assert!(toggle.contains(declaration), "{declaration}: {toggle}");
        }
        let header = css_rule(
            block,
            0,
            "    .app-frame--assistant-open .app-content > .context-header",
        );
        for declaration in ["grid-row: 1;", "grid-column: 2;"] {
            assert!(header.contains(declaration), "{declaration}: {header}");
        }
        let screen = css_rule(
            block,
            0,
            "    .app-frame--assistant-open .app-content > .app-main",
        );
        for declaration in ["grid-row: 2;", "grid-column: 1 / -1;"] {
            assert!(screen.contains(declaration), "{declaration}: {screen}");
        }
        // The tops align: the folded toggle's top padding is the header's
        // top margin.
        let fold = css
            .find("@media (max-width: 1391.98px) {")
            .expect("the fold");
        let folded = css_rule(css, fold, "    .app-frame--assistant-open .nav-toggle");
        assert!(
            folded.contains("padding: var(--ds-space-3) var(--ds-space-5) 0;"),
            "{folded}"
        );
        assert!(
            css_rule(css, 0, "  .context-header")
                .contains("margin: var(--ds-space-3) var(--ds-space-5) 0;"),
            "the header"
        );
        // Counter cases: the plain content stays one column, and below the
        // compact width the toggle keeps its own row.
        assert!(
            css_rule(css, 0, "  .app-content").contains("flex-direction: column;"),
            "the plain content"
        );
        let compact_fold = css
            .find("@media (max-width: 719.98px) {\n    .app-frame {")
            .expect("the compact fold");
        let own_row = css_rule(css, compact_fold, "    .nav-toggle");
        assert!(!own_row.contains("grid-"), "{own_row}");
    }

    /// S5 (12.25, K1 follow-up), 12.30: below the compact width the opened
    /// navigation, the toggle's row, the header and the screen scroll
    /// together: the frame is the scroll box (vertically; it still hides
    /// horizontal overflow), the navigation has no height cap or scroll box,
    /// the content column is no scroll box, and its screen grows with its
    /// content and is no scroll box or size container of its own. The rules
    /// come after the open frame's size container and the navigation's cap,
    /// so they win there too. From 1392px up nothing of it applies (12.33
    /// widens the page scroll to every width below that, see the next tests).
    #[test]
    fn below_the_compact_width_the_navigation_and_header_scroll_with_the_screen() {
        let css = include_str!("../../../style/tailwind.css");
        let compact = css_token(css, "ds-space-breakpoint-compact");
        let opener = format!(
            "@media (max-width: {}.98px) {{\n    .app-frame:not(.app-frame--signed-out) {{",
            compact - 1
        );
        let query = css.find(&opener).unwrap_or_else(|| panic!("{opener}"));
        let block = &css[query..query + css[query..].find("\n  }\n").expect("the query ends")];
        let frame = css_rule(block, 0, "    .app-frame:not(.app-frame--signed-out)");
        for declaration in [
            "display: block;",
            "overflow-x: hidden;",
            "overflow-y: auto;",
            "position: relative;",
            "scroll-padding: var(--ds-space-2);",
        ] {
            assert!(frame.contains(declaration), "{declaration}: {frame}");
        }
        assert!(!frame.contains("grid-"), "{frame}");
        let nav = css_rule(
            block,
            0,
            "    .app-frame .workspace-nav,\n    .app-frame--assistant-open .workspace-nav",
        );
        for declaration in ["max-height: none;", "overflow: visible;"] {
            assert!(nav.contains(declaration), "{declaration}: {nav}");
        }
        assert!(
            nav.contains(".app-frame--assistant-open .workspace-nav {"),
            "{nav}"
        );
        let column = css_rule(block, 0, "    .app-frame > .app-content");
        assert!(column.contains("overflow: visible;"), "{column}");
        let main = css_rule(block, 0, "    .app-content > .app-main");
        assert!(main.contains("flex: 1 0 auto;"), "{main}");
        let screen = css_rule(block, 0, "    .app-content > .app-main > .screen");
        for declaration in ["overflow: visible;", "container-type: normal;"] {
            assert!(screen.contains(declaration), "{declaration}: {screen}");
        }
        // Later than the rules they override at the same specificity.
        let sized = css
            .find("  .app-frame--assistant-open .app-main > .screen {")
            .expect("the open frame's screen");
        assert!(
            sized < query,
            "the compact screen comes after the sized one"
        );
        let capped = css
            .find("    .app-frame--assistant-open .workspace-nav {")
            .expect("the open frame's navigation");
        assert!(capped < query, "the lifted cap comes after the cap");
        assert!(css.find("  .app-content {").expect("the column") < query);
        // Counter cases: from the compact width up the column hides its
        // overflow, the screen scrolls, the header stays outside it, and no
        // other rule makes the frame or the column scroll.
        let base = css_rule(css, 0, "  .app-content");
        assert!(base.contains("overflow: hidden;"), "{base}");
        assert!(
            css_rule(css, 0, "  .screen").contains("overflow: auto;"),
            "the screen"
        );
        assert!(
            css_rule(css, 0, "  .context-header").contains("flex: 0 0 auto;"),
            "the header"
        );
        let base_frame = css_rule(css, 0, "  .app-frame");
        assert!(base_frame.contains("height: 100vh;"), "the frame");
        assert!(!base_frame.contains("overflow"), "{base_frame}");
        assert_eq!(
            css.matches("    .app-frame > .app-content {").count(),
            1,
            "one compact column rule"
        );
        assert_eq!(
            css.matches("overflow-y: auto;").count(),
            3,
            "three scroll owners: the compact frame, the folded frame and the content column"
        );
    }

    /// 12.33: from the compact width up to 1392px the page scrolls too, and
    /// the owner follows the navigation: with the open panel folding it, the
    /// frame is the scroll box (no 60vh cap on the opened navigation, the
    /// content column and the screen natural height, no size container, the
    /// toggle's grid kept inside the content); with the navigation column
    /// shown the content column scrolls header and screen together beside the
    /// fixed column; the signed-out frame is no part of it. From 1392px up
    /// none of these rules apply and the screen is the scroll box.
    #[test]
    fn from_the_compact_width_to_1392_the_page_scrolls_by_navigation_state() {
        let css = include_str!("../../../style/tailwind.css");
        let compact = css_token(css, "ds-space-breakpoint-compact");
        let folds_below = css_token(css, "ds-space-navigation-width")
            + 2 * css_token(css, "ds-space-5")
            + compact
            + css_token(css, "ds-space-5")
            + css_token(css, "ds-space-assistant-width");
        assert_eq!(folds_below, 1392);
        let opener = format!(
            "@media (min-width: {compact}px) and (max-width: {}.98px) {{\n    .app-frame--assistant-open {{\n      display: block;",
            folds_below - 1
        );
        let query = css.find(&opener).unwrap_or_else(|| panic!("{opener}"));
        let block = &css[query..query + css[query..].find("\n  }\n").expect("the query ends")];
        // The folded frame is the scroll owner, like the compact frame.
        let frame = css_rule(block, 0, "    .app-frame--assistant-open");
        for declaration in [
            "display: block;",
            "position: relative;",
            "overflow-x: hidden;",
            "overflow-y: auto;",
            "scroll-padding: var(--ds-space-2);",
        ] {
            assert!(frame.contains(declaration), "{declaration}: {frame}");
        }
        assert!(!frame.contains("grid-"), "{frame}");
        let nav = css_rule(block, 0, "    .app-frame--assistant-open .workspace-nav");
        for declaration in ["max-height: none;", "overflow: visible;"] {
            assert!(nav.contains(declaration), "{declaration}: {nav}");
        }
        let content = css_rule(block, 0, "    .app-frame--assistant-open > .app-content");
        for declaration in ["min-height: auto;", "overflow: visible;"] {
            assert!(content.contains(declaration), "{declaration}: {content}");
        }
        let folded_main = css_rule(
            block,
            0,
            "    .app-frame--assistant-open .app-content > .app-main",
        );
        assert!(folded_main.contains("flex: 1 0 auto;"), "{folded_main}");
        let folded_screen = css_rule(
            block,
            0,
            "    .app-frame--assistant-open .app-main > .screen",
        );
        for declaration in ["overflow: visible;", "container-type: normal;"] {
            assert!(
                folded_screen.contains(declaration),
                "{declaration}: {folded_screen}"
            );
        }
        // The navigation column shown: the content column scrolls.
        let plain = ".app-frame:not(.app-frame--assistant-open):not(.app-frame--signed-out)";
        let column = css_rule(block, 0, &format!("    {plain} > .app-content"));
        for declaration in [
            "overflow-x: hidden;",
            "overflow-y: auto;",
            "scroll-padding: var(--ds-space-2);",
        ] {
            assert!(column.contains(declaration), "{declaration}: {column}");
        }
        let main = css_rule(block, 0, &format!("    {plain} .app-content > .app-main"));
        assert!(main.contains("flex: 1 0 auto;"), "{main}");
        let screen = css_rule(block, 0, &format!("    {plain} .app-main > .screen"));
        for declaration in ["overflow: visible;", "container-type: normal;"] {
            assert!(screen.contains(declaration), "{declaration}: {screen}");
        }
        // The plain frame keeps its height and the navigation column: no
        // rule here makes it a block or lifts its height.
        assert!(
            !column.contains("display:") && !column.contains("height"),
            "{column}"
        );
        assert!(!block.contains("signed-out) {"), "{block}");
        assert!(!block.contains("100vh"), "{block}");
        // Counter cases, from 1392px up: the base frame, content and screen
        // are the fixed header over a scrolling screen, the open frame's
        // screen is the size container, and none of the page rules is
        // outside the two queries below 1392px.
        let base_frame = css_rule(css, 0, "  .app-frame");
        assert!(base_frame.contains("height: 100vh;"), "{base_frame}");
        assert!(!base_frame.contains("overflow"), "{base_frame}");
        assert!(
            css_rule(css, 0, "  .app-content").contains("overflow: hidden;"),
            "the base content"
        );
        assert!(
            css_rule(css, 0, "  .screen").contains("overflow: auto;"),
            "the base screen"
        );
        assert!(
            css_rule(css, 0, "  .app-frame--assistant-open .app-main > .screen")
                .contains("container-type: size;"),
            "the open frame's screen at 1392px and wider"
        );
        assert_eq!(
            css.matches("container-type: normal;").count(),
            3,
            "the compact, folded and plain screens lift the size container; nothing else does"
        );
    }

    /// 12.33: the private panel is capped by the window's height where the
    /// page scrolls (below 1392px: the screen is no size container, the frame
    /// is the window high scrollport the panel sticks in at `top: 0`), by
    /// the visible screen (`100cqb`) from 1392px up, and stays uncapped where
    /// it is stacked below the area (the container query comes after the
    /// window cap and wins).
    #[test]
    fn the_panel_is_capped_by_the_window_where_the_page_scrolls() {
        let css = include_str!("../../../style/tailwind.css");
        let base = css
            .find("  .private-facilitator {")
            .expect("the panel's rule");
        let panel = css_rule(css, base, "  .private-facilitator");
        assert!(panel.contains("max-height: 100cqb;"), "{panel}");
        assert!(panel.contains("position: sticky;"), "{panel}");
        assert!(panel.contains("top: 0;"), "{panel}");
        assert!(!panel.contains("100vh"), "{panel}");
        let opener = "@media (max-width: 1391.98px) {\n    .private-facilitator {";
        let page = css[base..].find(opener).expect("the page cap") + base;
        let capped = css_rule(css, page, "    .private-facilitator");
        assert!(capped.contains("max-height: 100vh;"), "{capped}");
        assert!(
            !capped.contains("top:") && !capped.contains("100cqb"),
            "{capped}"
        );
        let stacked = css
            .find("@container (width < ")
            .expect("the stacked panel's container query");
        assert!(page < stacked, "the stacked lift comes after the page cap");
        let lifted = css_rule(css, stacked, "    .private-facilitator");
        assert!(lifted.contains("max-height: none;"), "{lifted}");
    }

    /// The panel's ask fits its visible height on a 900px laptop window: the
    /// panel keeps the tight end of the spacing scale, its own disclosures
    /// are one control-high row while closed (the summary keeps the control
    /// minimum), and the question's private mark stands on the label's line
    /// in one grid with the field's parts.
    #[test]
    fn the_panel_keeps_its_ask_within_a_laptop_window() {
        let css = include_str!("../../../style/tailwind.css");
        let panel = css_rule(css, 0, "  .private-facilitator");
        for line in ["gap: var(--ds-space-3);", "padding: var(--ds-space-3);"] {
            assert!(panel.contains(line), "{line}: {panel}");
        }
        assert!(
            css_rule(css, 0, "  .private-facilitator__head").contains("gap: var(--ds-space-1);"),
            "the head"
        );
        let closed = css_rule(
            css,
            0,
            "  .private-facilitator__private-group > .detail-disclosure,\n  .private-facilitator__private-group > form > .detail-disclosure",
        );
        assert!(closed.contains("padding-block: 0;"), "{closed}");
        assert!(
            css_rule(css, 0, "  .detail-disclosure__summary")
                .contains("min-height: var(--ds-space-control-min);"),
            "the summary stays a control"
        );
        let question = css_rule(css, 0, "  .private-facilitator__question");
        assert!(question.contains("display: grid;"), "{question}");
        assert!(
            css_rule(css, 0, "  .private-facilitator__question > .input-control")
                .contains("display: contents;"),
            "the field lends its parts"
        );
        let label = css_rule(
            css,
            0,
            "  .private-facilitator__question > .input-control > .input-control__label",
        );
        assert!(label.contains("grid-row: 1;"), "{label}");
    }

    /// 14.1 D3 (supporting; the browser measurement in the e2e decides): the
    /// progress line beside `Ask privately` takes the rest of the row and
    /// shrinks there (no basis of its own, so it never wraps below the
    /// button), in the meta type; the row with something beside its button
    /// keeps one line and the button at its top, so a taller line never
    /// moves it; the elapsed seconds stay together. Every other action row
    /// still wraps and centres.
    #[test]
    fn the_progress_line_shrinks_beside_the_ask_instead_of_wrapping() {
        let css = include_str!("../../../style/tailwind.css");
        let line = css_rule(css, 0, "  .form-progress");
        for declaration in [
            "flex: 1 1 0;",
            "min-width: 0;",
            "align-self: center;",
            "font-size: var(--ds-type-meta-size);",
            "line-height: var(--ds-type-meta-line-height);",
        ] {
            assert!(line.contains(declaration), "{declaration}: {line}");
        }
        assert!(
            !line.contains("overflow"),
            "the sentence wraps, never clips: {line}"
        );
        let beside = css_rule(css, 0, "  .action-row--beside");
        assert!(beside.contains("flex-wrap: nowrap;"), "{beside}");
        assert!(beside.contains("align-items: flex-start;"), "{beside}");
        assert!(
            css_rule(css, 0, "  .form-progress__elapsed").contains("white-space: nowrap;"),
            "the seconds"
        );
        // Counter case: the plain row is as it was.
        let row = css_rule(css, 0, "  .action-row");
        assert!(row.contains("flex-wrap: wrap;"), "{row}");
        assert!(row.contains("align-items: center;"), "{row}");
        assert!(
            css.find("  .action-row {").unwrap() < css.find("  .action-row--beside {").unwrap(),
            "the modifier overrides the row"
        );
    }

    /// The file control's label names its input (`for` and `id`), in the default
    /// and the error state, so the input has an accessible name.
    #[test]
    fn a_file_control_is_named_by_its_label_in_every_state() {
        for (error, generation) in [(false, 0), (true, 3)] {
            let html = render(
                Picker,
                PickerProps {
                    error,
                    hint: false,
                    generation,
                },
            );
            assert!(html.contains("<label for=\"material-file\""), "{html}");
            let input = between(&html, "<input", ">");
            assert!(input.contains("id=\"material-file\""), "{input}");
            assert!(input.contains("type=\"file\""), "{input}");
            assert_eq!(input.contains("aria-invalid=\"true\""), error, "{input}");
        }
    }
}

#[cfg(test)]
mod work_mode_tests {
    use super::*;
    use crate::{test_support::ModeHarness, work_mode::WorkMode};

    fn draw(mode: WorkMode, applies: bool, reading: bool) -> String {
        dioxus_ssr::render_element(rsx! {
            ModeHarness { mode, applies,
                ActionControl {
                    id: "test-action",
                    label: "Test action",
                    kind: ActionKind::Secondary,
                    blocked_reason: "Visible reason",
                    stays_in_simple: reading,
                }
            }
        })
    }

    #[test]
    fn a_write_control_is_not_drawn_in_the_simple_view() {
        let full = draw(WorkMode::Full, true, false);
        assert!(full.contains("id=\"test-action\""), "{full}");
        assert_eq!(
            full.matches("id=\"test-action-reason\"").count(),
            1,
            "{full}"
        );
        let simple = draw(WorkMode::Simple, true, false);
        assert!(!simple.contains("test-action"), "{simple}");
        assert!(!simple.contains("Visible reason"), "{simple}");
    }

    #[test]
    fn reading_controls_stay_in_the_simple_view() {
        let html = draw(WorkMode::Simple, true, true);
        assert!(html.contains("id=\"test-action\""), "{html}");
        assert_eq!(
            html.matches("id=\"test-action-reason\"").count(),
            1,
            "{html}"
        );
    }

    #[test]
    fn the_sign_in_screen_keeps_its_controls_whatever_the_mode() {
        for mode in [WorkMode::Full, WorkMode::Simple] {
            let html = draw(mode, false, false);
            assert!(html.contains("id=\"test-action\""), "{html}");
        }
    }
}
