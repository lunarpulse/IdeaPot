//! permission-panel (DESIGN): who can open something and what it is used for,
//! and where a default and a member's own choice differ, each on its own row.
//! It names no surface: a surface gives the rows and the actions that belong
//! beside them (sharing, say).

use dioxus::prelude::*;

use crate::i18n::{use_text, Msg};

/// One row of the panel: what is asked, what is the case, and the marker a
/// surface may give the answer to find it by.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PanelRow {
    pub(crate) label: Msg,
    pub(crate) value: Msg,
    pub(crate) marker: Option<&'static str>,
    /// The element id of the value, when a surface or a test names the row.
    pub(crate) id: Option<&'static str>,
    /// Set on the value row of a numeric limit: `Some(Some(n))` a limit of
    /// `n`, `Some(None)` no limit configured. It becomes `data-limit` and
    /// `data-question-limit`.
    pub(crate) limit: Option<Option<u32>>,
}

impl PanelRow {
    pub(crate) fn new(label: Msg, value: Msg) -> Self {
        Self {
            label,
            value,
            marker: None,
            id: None,
            limit: None,
        }
    }

    pub(crate) fn marked(label: Msg, value: Msg, marker: &'static str) -> Self {
        Self {
            label,
            value,
            marker: Some(marker),
            id: None,
            limit: None,
        }
    }

    /// A row whose value is named by `id` and carries a numeric limit.
    pub(crate) fn limited(
        label: Msg,
        value: Msg,
        id: &'static str,
        limit: Option<Option<u32>>,
    ) -> Self {
        Self {
            label,
            value,
            marker: None,
            id: Some(id),
            limit,
        }
    }
}

/// The panel: a heading, the rows (the audience and what the effect really
/// is), an optional note and the actions that belong beside them. A
/// `focusable` panel takes the focus a confirmed change lands on
/// (`tabindex=-1`) and shows the landing ring (`focus-target`).
#[component]
pub(crate) fn PermissionPanel(
    id: String,
    heading: Msg,
    rows: Vec<PanelRow>,
    #[props(default)] nested: bool,
    #[props(default)] note: Option<Msg>,
    #[props(default)] focusable: bool,
    children: Element,
) -> Element {
    let t = use_text();
    rsx! {
        section {
            id: "{id}",
            class: if focusable { "permission-panel focus-target" } else { "permission-panel" },
            "data-component": "permission-panel",
            "aria-labelledby": "{id}-heading",
            tabindex: focusable.then_some("-1"),
            if nested {
                h4 { id: "{id}-heading", class: "type-label", "{t.get(heading.clone())}" }
            } else {
                h3 { id: "{id}-heading", class: "type-label", "{t.get(heading.clone())}" }
            }
            dl { class: "permission-panel__rows",
                for (index , row) in rows.iter().enumerate() {
                    dt { key: "{index}", "{t.get(row.label.clone())}" }
                    dd {
                        id: row.id,
                        "data-component": row.marker,
                        "data-limit": row.limit.map(limit_token),
                        "data-question-limit": row.limit.flatten().map(|limit| limit.to_string()),
                        "{t.get(row.value.clone())}"
                    }
                }
            }
            if let Some(note) = note {
                p { class: "type-meta", "{t.get(note.clone())}" }
            }
            {children}
        }
    }
}

/// The `data-limit` token of a numeric limit row.
fn limit_token(limit: Option<u32>) -> &'static str {
    if limit.is_some() {
        crate::machine_text::AUTOMATION_LIMIT_SET
    } else {
        crate::machine_text::AUTOMATION_LIMIT_UNSET
    }
}

/// The sentence of who can open a material, from its audience token and
/// whether it is online (only its registrant can open that, and those the
/// registrant shared its stored copy with).
pub(crate) fn who_can_open(audience: &str, online: bool) -> Msg {
    if online && !audience.starts_with(crate::machine_text::AUDIENCE_SHARED_WITH_YOU_PREFIX) {
        return Msg::PermissionOnline;
    }
    match audience {
        crate::machine_text::AUDIENCE_TOPIC_MEMBERS => Msg::PermissionTopicMembers,
        crate::machine_text::AUDIENCE_ONLY_ME => Msg::PermissionOnlyMe,
        // The recipients' names stay out of the panel (the sharing preview
        // shows them): the registrant still only shares by choice, and a
        // recipient is told it was shared with them.
        other if other.starts_with(crate::machine_text::AUDIENCE_SHARED_PREFIX) => {
            Msg::PermissionOnlyMe
        }
        other if other.starts_with(crate::machine_text::AUDIENCE_SHARED_WITH_YOU_PREFIX) => {
            Msg::PermissionSharedWithYou
        }
        other => Msg::ServerSentence(other.to_owned()),
    }
}

/// The sentence of what a material is used for: kept out of evidence and AI
/// context when excluded, never sent to the AI when online, otherwise both.
pub(crate) fn effect_of(excluded: bool, online: bool) -> Msg {
    match (excluded, online) {
        (true, _) => Msg::PermissionExcluded,
        (false, true) => Msg::PermissionEvidenceNoAi,
        (false, false) => Msg::PermissionEvidenceAndAi,
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use crate::i18n::Text;
    use ideapot_wire::UiLocale;

    #[component]
    fn HeadingHierarchy(nested: bool) -> Element {
        rsx! {
            if nested {
                h3 { "Material" }
            } else {
                h2 { "Settings" }
            }
            PermissionPanel {
                id: "hierarchy",
                heading: Msg::PermissionHeading,
                rows: vec![],
                nested,
            }
        }
    }

    #[test]
    fn permission_heading_is_one_level_below_its_screen_or_material_title() {
        for nested in [false, true] {
            let mut dom =
                VirtualDom::new_with_props(HeadingHierarchy, HeadingHierarchyProps { nested });
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom);
            let expected = if nested {
                vec!["<h3", "<h4"]
            } else {
                vec!["<h2", "<h3"]
            };
            let headings = html
                .match_indices("<h")
                .map(|(index, _)| &html[index..index + 3])
                .collect::<Vec<_>>();
            assert_eq!(headings, expected, "{html}");
            let level = if nested { 4 } else { 3 };
            let text = Text::new(UiLocale::En);
            assert!(
                html.contains(&format!(
                    "<h{level} id=\"hierarchy-heading\" class=\"type-label\">{}</h{level}>",
                    text.get(Msg::PermissionHeading)
                )),
                "{html}"
            );
            assert!(
                html.contains("aria-labelledby=\"hierarchy-heading\""),
                "{html}"
            );
        }
    }

    #[component]
    fn Panel(online: bool, excluded: bool, audience: String, with_default: bool) -> Element {
        let mut rows = vec![
            PanelRow::new(Msg::PermissionWho, who_can_open(&audience, online)),
            PanelRow::new(Msg::PermissionEffect, effect_of(excluded, online)),
        ];
        if with_default {
            rows.push(PanelRow::marked(
                Msg::PermissionDefault,
                Msg::DefaultNone,
                "sharing-default-source",
            ));
            rows.push(PanelRow::new(
                Msg::PermissionChoice,
                Msg::FormChooseExplicitly,
            ));
        }
        rsx! {
            PermissionPanel {
                id: "permission",
                heading: Msg::PermissionHeading,
                rows,
                note: if with_default { Some(Msg::PermissionDefaultNote) } else { None },
                p { id: "inside", "an action" }
            }
        }
    }

    fn render(online: bool, excluded: bool, audience: &str, with_default: bool) -> String {
        let mut vdom = VirtualDom::new_with_props(
            Panel,
            PanelProps {
                online,
                excluded,
                audience: audience.into(),
                with_default,
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn the_panel_says_the_actual_audience_and_effect() {
        let en = Text::new(UiLocale::En);
        let sentence = |msg: Msg| en.get(msg).into_owned();
        let cases = [
            // (online, excluded, audience, who, effect)
            (
                false,
                false,
                "Topic members",
                "Every topic member can open it.",
                "Can be cited as evidence and selected as input when you generate a private AI summary.",
            ),
            (
                false,
                false,
                "Only me",
                "Only you can open it, and anyone you explicitly share it with.",
                "Can be cited as evidence and selected as input when you generate a private AI summary.",
            ),
            (
                true,
                false,
                "Only me",
                "Only you can open it, and anyone you explicitly share its stored copy with.",
                "Can be cited as evidence; never sent to the AI.",
            ),
            (
                false,
                true,
                "Topic members",
                "Every topic member can open it.",
                "Not offered as evidence or AI context.",
            ),
            (
                true,
                true,
                "Only me",
                "Only you can open it, and anyone you explicitly share its stored copy with.",
                "Not offered as evidence or AI context.",
            ),
        ];
        for (online, excluded, audience, who, effect) in cases {
            let html = render(online, excluded, audience, false);
            let label = format!("{online}/{excluded}/{audience}");
            assert!(
                html.contains("data-component=\"permission-panel\""),
                "{html}"
            );
            assert!(html.contains(&format!("<dd>{who}</dd>")), "{label}: {html}");
            assert!(
                html.contains(&format!("<dd>{effect}</dd>")),
                "{label}: {html}"
            );
            // The other effects are not said.
            for other in [
                Msg::PermissionEvidenceAndAi,
                Msg::PermissionEvidenceNoAi,
                Msg::PermissionExcluded,
            ] {
                let other = sentence(other);
                assert_eq!(html.contains(&other), other == effect, "{label}: {other}");
            }
        }
        // The panel is a section named by its heading, with the action inside.
        let html = render(false, false, "Topic members", false);
        assert!(
            html.contains("aria-labelledby=\"permission-heading\""),
            "{html}"
        );
        assert!(html.contains("id=\"permission-heading\""), "{html}");
        assert!(html.contains("<dt>Who can open it</dt>"), "{html}");
        assert!(html.contains("<dt>Evidence and AI context</dt>"), "{html}");
        assert!(html.contains("<p id=\"inside\">an action</p>"), "{html}");
        // An unknown audience token is shown as the server said it, never guessed.
        let html = render(false, false, "Somebody else", false);
        assert!(html.contains("<dd>Somebody else</dd>"), "{html}");
    }

    #[test]
    fn the_panel_keeps_default_and_choice_apart() {
        let html = render(false, false, "Topic members", true);
        let default = html.find("<dt>Default</dt>").expect("a default row");
        let choice = html.find("<dt>Your choice</dt>").expect("a choice row");
        assert!(default < choice, "{html}");
        // The default is found by its marker; the choice is a row of its own.
        assert!(
            html.contains(
                "<dd data-component=\"sharing-default-source\">No sharing default is set. Choose explicitly.</dd>"
            ),
            "{html}"
        );
        assert!(html.contains("<dd>Choose explicitly</dd>"), "{html}");
        assert!(
            html.contains(
                "A default applies only to new materials; it never reveals earlier ones."
            ),
            "{html}"
        );
        // Positive control: without the rows, nothing of them is drawn.
        let html = render(false, false, "Topic members", false);
        assert!(!html.contains("Default"), "{html}");
        assert!(!html.contains("Your choice"), "{html}");
        assert!(!html.contains("sharing-default-source"), "{html}");
    }

    #[test]
    fn a_decorated_audience_is_explained_without_a_name() {
        // The shapes the server gives (`application/src/services/workbench.rs`).
        assert_eq!(
            who_can_open("Only me · shared with joon, mina", false),
            Msg::PermissionOnlyMe
        );
        assert_eq!(
            who_can_open("Shared with you by tracer_owner", false),
            Msg::PermissionSharedWithYou
        );
        // Online material is the registrant's and whoever it was shared with;
        // the person it was shared with is told so, not that it is theirs alone.
        assert_eq!(
            who_can_open("Only me · shared with joon", true),
            Msg::PermissionOnline
        );
        assert_eq!(
            who_can_open("Shared with you by tracer_owner", true),
            Msg::PermissionSharedWithYou
        );
        // Nothing else is guessed: an unknown token is the server's own words.
        assert_eq!(
            who_can_open("Somebody else", false),
            Msg::ServerSentence("Somebody else".into())
        );
        for audience in [
            "Only me · shared with joon, mina",
            "Shared with you by tracer_owner",
        ] {
            let html = render(false, false, audience, false);
            assert!(
                !html.contains("joon") && !html.contains("tracer_owner"),
                "{html}"
            );
        }
    }

    #[component]
    fn Landed(focusable: bool) -> Element {
        rsx! {
            PermissionPanel {
                id: "settings-sharing",
                heading: Msg::PermissionHeading,
                rows: vec![],
                focusable,
            }
        }
    }

    #[test]
    fn a_focusable_panel_can_take_the_focus_and_a_plain_one_cannot() {
        let render = |focusable| {
            let mut vdom = VirtualDom::new_with_props(Landed, LandedProps { focusable });
            vdom.rebuild_in_place();
            dioxus_ssr::render(&vdom)
        };
        let landed = render(true);
        assert!(
            landed.contains("aria-labelledby=\"settings-sharing-heading\" tabindex=\"-1\""),
            "{landed}"
        );
        // It shows the landing ring of every focus target.
        assert!(
            landed.contains(
                "<section id=\"settings-sharing\" class=\"permission-panel focus-target\""
            ),
            "{landed}"
        );
        // Positive control: the default panel is no focus target.
        let plain = render(false);
        assert!(
            plain.contains("<section id=\"settings-sharing\" class=\"permission-panel\""),
            "{plain}"
        );
        assert!(!plain.contains("tabindex"), "{plain}");
        assert!(!plain.contains("focus-target"), "{plain}");
    }
}
