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
/// `pressed` makes it a toggle button (`aria-pressed`).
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
    #[props(default)] pressed: Option<bool>,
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
            "aria-pressed": pressed.map(|on| if on { "true" } else { "false" }),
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
/// row is the target.
#[component]
pub fn CheckOption(
    id: String,
    label: String,
    checked: bool,
    #[props(default)] onchange: Option<EventHandler<FormEvent>>,
) -> Element {
    rsx! {
        label { class: "choice-group__option", r#for: "{id}",
            input {
                id: "{id}",
                class: "choice-group__check",
                r#type: "checkbox",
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

/// A status sentence. Success and info are polite `status`; warning and error
/// are `alert`. The symbol is drawn by the stylesheet (a `::before` with an
/// empty alternative text), so it is neither part of the element's text nor
/// announced; the text carries the meaning, so colour is never the only signal.
#[component]
pub fn FeedbackMessage(id: String, tone: Tone, text: String) -> Element {
    let role = match tone {
        Tone::Success | Tone::Info => "status",
        Tone::Warning | Tone::Error => "alert",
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
    rsx! {
        details { id: "{id}", class: "detail-disclosure", "data-component": "detail-disclosure",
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
}
