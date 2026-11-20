//! The header of every surface of a topic the viewer may open: the area's name
//! and the topic's title, which is the page's one level-one heading. The shell
//! renders it only for a topic found in the viewer's own topic list, so a
//! refused, missing or malformed topic never gets one.
//!
//! On the topic's four screens (overview, evidence and claims, understanding
//! and stance, decision) it also carries what the topic frame has read: the
//! purpose and versions, the one "how current is this" line with its read-again
//! control, and the content-view choice. Those facts name the topic they were
//! read for and are shown only for the header's own topic. The work mode area
//! is its last child; the read-again control and the content-view choice stay
//! in the simple view.

use dioxus::prelude::*;

use crate::controls::{ActionControl, ActionKind, FeedbackMessage, Tone};
use crate::i18n::{use_text, Msg};
use crate::workspace_nav::Area;

/// Which content the topic's screens show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContentView {
    Exploration,
    Official,
}

/// How current what the screen shows is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Freshness {
    Current,
    Updating,
    NotCurrent,
}

/// Who changed the purpose, when and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PurposeChange {
    pub(crate) by: String,
    pub(crate) at_micros: i64,
    pub(crate) reason: String,
}

/// What the header shows of the topic, as the frame read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeaderFacts {
    pub(crate) topic_id: String,
    pub(crate) purpose: String,
    pub(crate) purpose_version: u64,
    pub(crate) topic_version: u64,
    pub(crate) purpose_change: Option<PurposeChange>,
    pub(crate) freshness: Freshness,
}

/// What the shell shares with the topic frame and the header (inside the
/// epoch-keyed shell, so a permission change removes it with the screen).
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct TopicContext {
    /// Set by the frame while it shows an accessible topic; `None` otherwise.
    pub(crate) facts: Signal<Option<HeaderFacts>>,
    pub(crate) view: Signal<ContentView>,
    /// Raised by the header's read-again control; the frame reads again.
    pub(crate) read_again: Signal<u64>,
    /// Whether the private AI panel is open (the frame owns what is in it;
    /// the header's button and the panel's own close control flip this).
    pub(crate) assistant: Signal<bool>,
}

impl TopicContext {
    pub(crate) fn provide() -> TopicContext {
        let context = TopicContext {
            facts: use_signal(|| None),
            view: use_signal(|| ContentView::Exploration),
            read_again: use_signal(|| 0),
            assistant: use_signal(|| false),
        };
        use_context_provider(|| context)
    }
}

/// The header's text for how current the screen is, and its tone.
fn freshness_line(freshness: Freshness) -> (Msg, Tone) {
    match freshness {
        Freshness::Current => (Msg::FreshnessCurrent, Tone::Info),
        Freshness::Updating => (Msg::FreshnessUpdating, Tone::Info),
        Freshness::NotCurrent => (Msg::FreshnessNotCurrent, Tone::Warning),
    }
}

/// Whether the content-view choice applies to an area (EXPERIENCE: context
/// views on the overview, evidence and claims, and decision).
fn shows_content_views(area: Area) -> bool {
    matches!(area, Area::Overview | Area::Evidence | Area::Decision)
}

/// Whether an area is one of the topic frame's screens (the artifacts area
/// is its seventh, client relay its eighth, settings its ninth).
fn is_topic_screen(area: Area) -> bool {
    matches!(
        area,
        Area::Overview
            | Area::Evidence
            | Area::Understanding
            | Area::Decision
            | Area::Concepts
            | Area::Impact
            | Area::Artifacts
            | Area::ClientRelay
            | Area::SharingSettings
    )
}

#[component]
pub(crate) fn ContextHeader(
    area: Msg,
    title: String,
    topic_id: String,
    area_kind: Area,
) -> Element {
    let t = use_text();
    let area = t.get(area);
    let context = try_use_context::<TopicContext>();
    let facts = context
        .filter(|_| is_topic_screen(area_kind))
        .and_then(|context| (context.facts)())
        .filter(|facts| facts.topic_id == topic_id);
    rsx! {
        header { class: "context-header", "data-component": "context-header",
            p { class: "type-meta", "{area}" }
            h1 { class: "type-heading", "{title}" }
            if let Some(facts) = facts {
                p {
                    id: "context-purpose",
                    class: "type-body focus-target",
                    tabindex: "-1",
                    "{t.get(Msg::HeaderPurpose(facts.purpose.clone()))}"
                }
                p { class: "type-meta",
                    {t.get(Msg::HeaderVersions { purpose: facts.purpose_version, topic: facts.topic_version }).into_owned()}
                }
                if let Some(change) = &facts.purpose_change {
                    p { class: "type-meta",
                        {t.get(Msg::PurposeChanged { by: change.by.clone(), at: crate::workbench::utc(change.at_micros, &t), reason: change.reason.clone() }).into_owned()}
                    }
                }
                if let Some(context) = context {
                    div { class: "freshness", "data-component": "freshness",
                        FeedbackMessage {
                            id: "topic-freshness",
                            tone: freshness_line(facts.freshness).1,
                            text: t.get(freshness_line(facts.freshness).0).into_owned(),
                        }
                        ReadAgain { context }
                    }
                    if shows_content_views(area_kind) {
                        ContextViews { context }
                    }
                    div { class: "action-row",
                        crate::private_facilitator::PanelToggle { context }
                    }
                }
            }
            crate::work_mode::WorkModeControl {}
        }
    }
}

/// The read-again control: both reads of the topic again, and a rejected
/// draft is dropped, as the reload it replaces did.
#[component]
fn ReadAgain(context: TopicContext) -> Element {
    let t = use_text();
    rsx! {
        ActionControl {
            id: "topic-read-again",
            label: t.get(Msg::ReadAgain).into_owned(),
            kind: ActionKind::Secondary,
            stays_in_simple: true,
            onclick: move |_| {
                let mut read_again = context.read_again;
                read_again += 1;
            },
        }
    }
}

/// Exploration or official view. The choice is marked in text as well as in
/// `aria-pressed`, so it is never carried by colour alone.
#[component]
fn ContextViews(context: TopicContext) -> Element {
    let t = use_text();
    let selected = (context.view)();
    rsx! {
        div {
            role: "group",
            "aria-label": "{t.get(Msg::ContentViewsLabel)}",
            class: "context-views",
            "data-component": "context-views",
            for (view , label , id) in [
                (ContentView::Exploration, Msg::ContentViewExploration, "view-exploration"),
                (ContentView::Official, Msg::ContentViewOfficial, "view-official"),
            ] {
                span { key: "{id}",
                    ActionControl {
                        id,
                        label: t.get(label).into_owned(),
                        kind: ActionKind::Secondary,
                        stays_in_simple: true,
                        pressed: Some(selected == view),
                        onclick: move |_| {
                            let mut view_signal = context.view;
                            view_signal.set(view);
                        },
                    }
                    if selected == view {
                        span { class: "context-views__selected", "aria-hidden": "true",
                            "{t.get(Msg::ViewSelected)}"
                        }
                    }
                }
            }
        }
    }
}

/// Whether the shell currently shows the context header (whose title is the
/// page's `h1`). The shell provides it; a screen reads it through
/// [`StandInHeading`].
#[derive(Clone, Copy)]
pub(crate) struct HeaderShown(pub(crate) Signal<bool>);

/// The topic whose frame is showing its refusal (its id), set by the topic
/// frame while a coded refusal of any of its reads is in force and cleared
/// when it lifts. The shell provides it and names that topic nowhere (the
/// navigation, the context header, the page title) even while its own topic
/// list, read again only after the refusal, still holds it.
#[derive(Clone, Copy)]
pub(crate) struct RefusedTopic(pub(crate) Signal<Option<String>>);

/// The heading of a screen that stands in for a topic surface (refusal, load
/// failure, render failure). It is the page's one `h1` unless the context header
/// already is, in which case it is an `h2`.
#[component]
pub(crate) fn StandInHeading(children: Element) -> Element {
    let header_shown = try_use_context::<HeaderShown>().is_some_and(|shown| (shown.0)());
    rsx! {
        if header_shown {
            h2 { class: "type-heading", {children} }
        } else {
            h1 { class: "type-heading", {children} }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[component]
    fn Harness(header_shown: Option<bool>) -> Element {
        let shown = use_signal(|| header_shown.unwrap_or(false));
        if header_shown.is_some() {
            use_context_provider(|| HeaderShown(shown));
        }
        rsx! { StandInHeading { "Topic unavailable" } }
    }

    fn render(header_shown: Option<bool>) -> String {
        let mut vdom = VirtualDom::new_with_props(Harness, HarnessProps { header_shown });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn a_stand_in_heading_is_the_one_h1_unless_the_context_header_is() {
        for none_or_hidden in [render(None), render(Some(false))] {
            assert!(none_or_hidden.contains("<h1"), "{none_or_hidden}");
            assert!(!none_or_hidden.contains("<h2"), "{none_or_hidden}");
        }
        let under_header = render(Some(true));
        assert!(under_header.contains("<h2"), "{under_header}");
        assert!(!under_header.contains("<h1"), "{under_header}");
    }

    #[derive(Clone, PartialEq, Props)]
    struct HeaderProps {
        /// The topic the frame's facts were read for, if it read any.
        facts_for: Option<&'static str>,
        area: Area,
        open: bool,
    }

    #[component]
    fn HeaderHarness(props: HeaderProps) -> Element {
        let facts = props.facts_for.map(|topic| HeaderFacts {
            topic_id: topic.to_owned(),
            purpose: "Ship".into(),
            purpose_version: 1,
            topic_version: 1,
            purpose_change: None,
            freshness: Freshness::Current,
        });
        use_context_provider(|| TopicContext {
            facts: Signal::new(facts),
            view: Signal::new(ContentView::Exploration),
            read_again: Signal::new(0),
            assistant: Signal::new(props.open),
        });
        rsx! {
            ContextHeader {
                area: props.area.label(),
                title: "Pilot".to_owned(),
                topic_id: "t1".to_owned(),
                area_kind: props.area,
            }
        }
    }

    fn render_header(facts_for: Option<&'static str>, area: Area, open: bool) -> String {
        let mut vdom = VirtualDom::new_with_props(
            HeaderHarness,
            HeaderProps {
                facts_for,
                area,
                open,
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn the_header_offers_the_private_panel_only_on_an_accessible_topic_screen() {
        // The nine screens of the topic the frame read: one button, closed,
        // naming the panel it controls.
        for area in [
            Area::Overview,
            Area::Evidence,
            Area::Understanding,
            Area::Decision,
            Area::Concepts,
            Area::Impact,
            Area::Artifacts,
            Area::ClientRelay,
            Area::SharingSettings,
        ] {
            let html = render_header(Some("t1"), area, false);
            assert_eq!(
                html.matches(">Private questions</button>").count(),
                1,
                "{area:?}: {html}"
            );
            assert!(
                html.contains("aria-expanded=\"false\"")
                    && html.contains("aria-controls=\"private-facilitator\""),
                "{area:?}: {html}"
            );
        }
        let open = render_header(Some("t1"), Area::Evidence, true);
        assert!(open.contains("aria-expanded=\"true\""), "{open}");
        // The frame read no facts (the topic is not accessible, or nothing is
        // read yet): no button.
        assert!(!render_header(None, Area::Evidence, false).contains("Private questions"));
        // The facts of another topic are not this topic's.
        assert!(!render_header(Some("t2"), Area::Evidence, false).contains("Private questions"));
        // Every topic screen is one of the frame's: the settings screen has
        // the panel too, and so does it lose it with the facts.
        assert!(!render_header(None, Area::SharingSettings, false).contains("Private questions"));
        assert!(
            !render_header(Some("t2"), Area::SharingSettings, false).contains("Private questions")
        );
    }

    #[test]
    fn the_concepts_and_impact_screens_have_the_topics_facts_and_read_again_but_no_content_views() {
        for area in [
            Area::Concepts,
            Area::Impact,
            Area::Artifacts,
            Area::ClientRelay,
            Area::SharingSettings,
        ] {
            let html = render_header(Some("t1"), area, false);
            for present in [
                "id=\"context-purpose\"",
                "data-component=\"freshness\"",
                "id=\"topic-read-again\"",
            ] {
                assert!(html.contains(present), "{area:?} {present}: {html}");
            }
            assert!(
                !html.contains("data-component=\"context-views\""),
                "{area:?}: {html}"
            );
        }
        // Positive control: a screen with content views draws them.
        let decision = render_header(Some("t1"), Area::Decision, false);
        assert!(
            decision.contains("data-component=\"context-views\""),
            "{decision}"
        );
    }

    #[test]
    fn the_header_shows_the_work_mode_on_every_area() {
        use crate::{test_support::ModeHarness, work_mode::WorkMode};
        for area in [
            Area::Overview,
            Area::Evidence,
            Area::Understanding,
            Area::Decision,
            Area::Concepts,
            Area::Impact,
            Area::Artifacts,
            Area::ClientRelay,
            Area::SharingSettings,
        ] {
            for facts_for in [None, Some("t1"), Some("t2")] {
                for mode in [WorkMode::Full, WorkMode::Simple] {
                    let html = dioxus_ssr::render_element(rsx! {
                        ModeHarness { mode,
                            HeaderHarness { facts_for, area, open: false }
                        }
                    });
                    assert_eq!(html.matches("id=\"work-mode\"").count(), 1, "{html}");
                    let at = html.find("id=\"work-mode\"").unwrap();
                    assert!(
                        at > html.rfind("<header").unwrap()
                            && at < html.rfind("</header>").unwrap(),
                        "{html}"
                    );
                    assert!(html[at..].ends_with("</div></header>"), "{html}");
                    assert!(html.contains("aria-label=\"Work mode\""), "{html}");
                    assert_eq!(
                        html.contains("id=\"work-mode-note\""),
                        mode == WorkMode::Simple,
                        "{html}"
                    );
                    if mode == WorkMode::Simple {
                        assert!(
                            html.contains("aria-describedby=\"work-mode-note\""),
                            "{html}"
                        );
                        assert!(html.contains(">Switch to full work</button>"), "{html}");
                    } else {
                        assert!(html.contains(">Switch to simple view</button>"), "{html}");
                    }
                    assert!(
                        crate::test_support::repeated_ids(&html).is_empty(),
                        "{html}"
                    );
                }
            }
        }
    }
}
