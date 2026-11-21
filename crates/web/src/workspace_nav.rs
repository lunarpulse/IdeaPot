//! The workspace navigation of the application shell: Home, the current topic
//! with its areas, the signed-in person, sign-out and the display language. On
//! a compact screen it folds behind a toggle that opens it without trapping
//! focus.
//!
//! A topic is named only from the list read the signed-in person is allowed to
//! see (`list_topics_reflected`, already filtered by access). A path whose topic
//! id is not in that list (not accessible, missing, malformed, the list is
//! still loading or failed, or the topic frame shows its refusal) gets exactly
//! the same model as a path with no topic, so the shell cannot tell a refused
//! topic from an absent one.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_wire::{SignedInWire, TopicListItemWire};

use crate::context_header::RefusedTopic;
use crate::controls::{ActionControl, ActionKind};
use crate::i18n::{use_text, Msg};
use crate::locale_switch::LocaleSwitch;
use crate::routes::Route;

#[cfg(feature = "web")]
use crate::routes::list_topics_reflected;

/// The areas a topic route can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Area {
    Overview,
    Evidence,
    Understanding,
    Decision,
    Impact,
    Artifacts,
    Concepts,
    ClientRelay,
    SharingSettings,
}

impl Area {
    /// The area a route shows, for topic routes only.
    pub(crate) fn of(route: &Route) -> Option<Area> {
        match route {
            Route::Topic { .. } => Some(Area::Overview),
            Route::Evidence { .. } => Some(Area::Evidence),
            Route::Understanding { .. } => Some(Area::Understanding),
            Route::Decision { .. } => Some(Area::Decision),
            Route::ImpactReview { .. } => Some(Area::Impact),
            Route::Artifacts { .. } | Route::Handoff { .. } => Some(Area::Artifacts),
            Route::Concepts { .. } => Some(Area::Concepts),
            Route::ClientRelay { .. } => Some(Area::ClientRelay),
            Route::SharingSettings { .. } => Some(Area::SharingSettings),
            Route::Home {} | Route::Login {} | Route::NotFound { .. } => None,
        }
    }

    pub(crate) fn label(self) -> Msg {
        match self {
            Area::Overview => Msg::AreaOverview,
            Area::Evidence => Msg::AreaEvidence,
            Area::Understanding => Msg::AreaUnderstanding,
            Area::Decision => Msg::AreaDecision,
            Area::Impact => Msg::AreaImpact,
            Area::Artifacts => Msg::AreaArtifacts,
            Area::Concepts => Msg::AreaConcepts,
            Area::ClientRelay => Msg::AreaClientRelay,
            Area::SharingSettings => Msg::AreaSharingSettings,
        }
    }
}

/// The topic id a route names, whether or not the viewer may open it.
pub(crate) fn topic_id_of(route: &Route) -> Option<&str> {
    match route {
        Route::Topic { id } => Some(id),
        Route::Evidence { topic_id }
        | Route::Understanding { topic_id }
        | Route::Decision { topic_id }
        | Route::SharingSettings { topic_id }
        | Route::ImpactReview { topic_id }
        | Route::ClientRelay { topic_id }
        | Route::Artifacts { topic_id }
        | Route::Handoff { topic_id }
        | Route::Concepts { topic_id } => Some(topic_id),
        Route::Home {} | Route::Login {} | Route::NotFound { .. } => None,
    }
}

/// A topic the viewer may open, as the shell shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CurrentTopic {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) area: Area,
}

/// What the shell knows about where the viewer is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NavModel {
    /// Set only when the route's topic is in the viewer's own topic list.
    pub(crate) current: Option<CurrentTopic>,
    pub(crate) home_current: bool,
    /// Where the display-language form returns to. Never a path that names a
    /// topic the viewer cannot open.
    pub(crate) return_to: String,
}

impl NavModel {
    /// The topic title the page title may carry: the same single source as the
    /// navigation and the context header.
    pub(crate) fn topic_title(&self) -> Option<String> {
        self.current.as_ref().map(|current| current.title.clone())
    }
}

/// The shell's model for a route and the viewer's topic list (`None` while the
/// list is loading, failed or not read).
pub(crate) fn nav_model(route: &Route, topics: Option<&[TopicListItemWire]>) -> NavModel {
    let current = topic_id_of(route)
        .zip(Area::of(route))
        .and_then(|(id, area)| {
            topics?
                .iter()
                .find(|topic| topic.topic_id.to_string() == id)
                .map(|topic| CurrentTopic {
                    id: id.to_owned(),
                    title: topic.title.clone(),
                    area,
                })
        });
    let return_to = if current.is_some() || matches!(route, Route::Home {} | Route::Login {}) {
        route.to_string()
    } else {
        "/".to_owned()
    };
    NavModel {
        current,
        home_current: matches!(route, Route::Home {}),
        return_to,
    }
}

/// What starts a read of the topic list: the address, while it names a topic.
/// Two areas of one topic differ, so moving between them reads again.
fn list_read_trigger(route: &Route, topic_id: Option<&str>) -> Option<String> {
    topic_id.map(|_| route.to_string())
}

/// The viewer's topic list for the shell, read only while the route names a
/// topic. It is read again on a topic change notification and when the route's
/// topic changes; a result for another topic id is never shown. Rendering on
/// the server never reads it, so the server HTML names no topic. While the
/// topic frame shows its refusal of the route's topic ([`RefusedTopic`]) there
/// is no list: the refusal reaches the frame's reads before this list is read
/// again, and the topic is named nowhere meanwhile.
pub(crate) fn use_topic_list(
    route: &Route,
    topic_id: Option<String>,
) -> Option<Vec<TopicListItemWire>> {
    let refused = try_use_context::<RefusedTopic>();
    let trigger = list_read_trigger(route, topic_id.as_deref());
    #[cfg(not(feature = "web"))]
    let _ = &trigger;
    #[cfg(feature = "web")]
    let mut list = use_signal(|| None::<(String, Vec<TopicListItemWire>)>);
    #[cfg(not(feature = "web"))]
    let list = use_signal(|| None::<(String, Vec<TopicListItemWire>)>);
    #[cfg(feature = "web")]
    {
        let minimum = crate::live_updates::use_minimum(None, &[ideapot_wire::ChangeKind::Topic]);
        let mut generation = use_signal(|| 0u64);
        use_effect(use_reactive!(|topic_id, trigger| {
            // `trigger` makes a move to another area of the same topic read
            // again, so a transient failure is retried by navigating.
            let _ = &trigger;
            let minimum = minimum().cursor;
            let current = generation.peek().wrapping_add(1);
            generation.set(current);
            let Some(topic_id) = topic_id else {
                list.set(None);
                return;
            };
            spawn(async move {
                let result =
                    crate::live_updates::read_reflected(|| list_topics_reflected(minimum.clone()))
                        .await;
                if *generation.peek() != current {
                    return;
                }
                // A failed read leaves no topic information at all.
                list.set(result.ok().map(|(items, _)| (topic_id, items)));
            });
        }));
    }
    // Tests stand in for the browser's read with a seeded list.
    #[cfg(test)]
    let seeded = try_use_context::<SeededTopicList>();
    if topic_id.is_some()
        && refused.is_some_and(|RefusedTopic(refused)| *refused.read() == topic_id)
    {
        return None;
    }
    #[cfg(test)]
    if let (Some(seed), Some(_)) = (seeded, &topic_id) {
        return Some(seed.0);
    }
    let held = list.read();
    match (&*held, topic_id) {
        (Some((read_for, items)), Some(wanted)) if *read_for == wanted => Some(items.clone()),
        _ => None,
    }
}

/// The topic list a test provides in place of the browser's read (the server
/// render never reads it).
#[cfg(test)]
#[derive(Clone)]
pub(crate) struct SeededTopicList(pub(crate) Vec<TopicListItemWire>);

/// What focus moves to after a render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavFocus {
    FirstLink,
    Toggle,
    Main,
}

/// The compact navigation's open state and the elements focus moves between.
/// `Copy`, so event handlers take it by value.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct NavControl {
    open: Signal<bool>,
    toggle: Signal<Option<Rc<MountedData>>>,
    first_link: Signal<Option<Rc<MountedData>>>,
    main: Signal<Option<Rc<MountedData>>>,
    focus: Signal<Option<NavFocus>>,
}

pub(crate) fn use_nav_control() -> NavControl {
    let open = use_signal(|| false);
    let toggle = use_signal(|| None::<Rc<MountedData>>);
    let first_link = use_signal(|| None::<Rc<MountedData>>);
    let main = use_signal(|| None::<Rc<MountedData>>);
    let mut focus = use_signal(|| None::<NavFocus>);
    // Focus moves after the render that shows the navigation: a hidden element
    // cannot take focus.
    use_effect(move || {
        let Some(target) = focus() else {
            return;
        };
        focus.set(None);
        if target == NavFocus::Main {
            crate::section_scroll::focus_main_when_settled();
        }
        let element = match target {
            NavFocus::FirstLink => first_link.peek().clone(),
            NavFocus::Toggle => toggle.peek().clone(),
            NavFocus::Main => main.peek().clone(),
        };
        if let Some(element) = element {
            spawn(async move {
                let _ = element.set_focus(true).await;
            });
        }
    });
    NavControl {
        open,
        toggle,
        first_link,
        main,
        focus,
    }
}

impl NavControl {
    pub(crate) fn is_open(&self) -> bool {
        (self.open)()
    }

    /// The toggle: opens (focus to the first link) or closes (focus stays).
    fn toggle_open(&mut self) {
        if self.is_open() {
            self.open.set(false);
        } else {
            self.open.set(true);
            self.focus.set(Some(NavFocus::FirstLink));
        }
    }

    /// Escape inside the open navigation: close it and return to the toggle.
    fn escape(&mut self) {
        if self.is_open() {
            self.open.set(false);
            self.focus.set(Some(NavFocus::Toggle));
        }
    }

    /// A navigation link was chosen: close the navigation; the new screen's
    /// content gets focus.
    fn after_navigation(&mut self) {
        self.open.set(false);
        self.focus.set(Some(NavFocus::Main));
    }

    /// Records the main content element focus returns to.
    pub(crate) fn set_main(&mut self, element: Rc<MountedData>) {
        self.main.set(Some(element));
    }
}

/// The compact-width toggle. Hidden by the stylesheet at wide widths.
#[component]
pub(crate) fn NavToggle(control: NavControl) -> Element {
    let t = use_text();
    rsx! {
        div { class: "nav-toggle",
            ActionControl {
                id: "nav-toggle",
                stays_in_simple: true,
                label: t.get(Msg::NavOpen).into_owned(),
                kind: ActionKind::Secondary,
                expanded: control.is_open(),
                controls: "workspace-nav".to_string(),
                onmounted: move |event: MountedEvent| {
                    let mut control = control;
                    control.toggle.set(Some(event.data()));
                },
                onclick: move |_| {
                    let mut control = control;
                    control.toggle_open();
                },
            }
        }
    }
}

/// One area link: a route link, marked current in text as well as in
/// `aria-current`. A plain anchor that moves through the router (a modified
/// click keeps the browser's behavior): `Link` writes its own `aria-current`
/// and a second one from here would be a duplicate attribute (or, as `None`,
/// remove it on the client), so the model alone decides it.
#[component]
fn AreaLink(to: Route, label: Msg, current: bool, control: NavControl) -> Element {
    let t = use_text();
    let label = t.get(label);
    let href = to.to_string();
    rsx! {
        li {
            a {
                href: "{href}",
                class: "workspace-nav__link",
                aria_current: current.then_some("page"),
                onclick: move |event: MouseEvent| {
                    let mut control = control;
                    if event.modifiers().is_empty() {
                        event.prevent_default();
                        navigator().push(to.clone());
                    }
                    control.after_navigation();
                },
                "{label}"
            }
            if current {
                span { class: "workspace-nav__marker", "{t.get(Msg::NavCurrentLocation)}" }
            }
        }
    }
}

#[component]
fn TopicSection(topic: CurrentTopic, control: NavControl) -> Element {
    let t = use_text();
    let id = topic.id.clone();
    let area = topic.area;
    rsx! {
        p { class: "workspace-nav__label", "{t.get(Msg::NavCurrentTopicGroup)}" }
        p { class: "workspace-nav__topic", "{topic.title}" }
        p { id: "nav-main-flow", class: "workspace-nav__label", "{t.get(Msg::NavMainFlow)}" }
        ul { class: "workspace-nav__list", "aria-labelledby": "nav-main-flow",
            AreaLink {
                to: Route::Topic { id: id.clone() },
                label: Msg::AreaOverview,
                current: area == Area::Overview,
                control,
            }
            AreaLink {
                to: Route::Evidence {
                    topic_id: id.clone(),
                },
                label: Msg::AreaEvidence,
                current: area == Area::Evidence,
                control,
            }
            AreaLink {
                to: Route::Understanding {
                    topic_id: id.clone(),
                },
                label: Msg::AreaUnderstanding,
                current: area == Area::Understanding,
                control,
            }
            AreaLink {
                to: Route::Decision {
                    topic_id: id.clone(),
                },
                label: Msg::AreaDecision,
                current: area == Area::Decision,
                control,
            }
        }
        p { id: "nav-other", class: "workspace-nav__label workspace-nav__divider",
            "{t.get(Msg::NavOtherAreas)}"
        }
        ul { class: "workspace-nav__list", "aria-labelledby": "nav-other",
            AreaLink {
                to: Route::ImpactReview {
                    topic_id: id.clone(),
                },
                label: Msg::AreaImpact,
                current: area == Area::Impact,
                control,
            }
            AreaLink {
                to: Route::Artifacts {
                    topic_id: id.clone(),
                },
                label: Msg::AreaArtifacts,
                current: area == Area::Artifacts,
                control,
            }
            AreaLink {
                to: Route::Concepts {
                    topic_id: id.clone(),
                },
                label: Msg::AreaConcepts,
                current: area == Area::Concepts,
                control,
            }
            AreaLink {
                to: Route::ClientRelay { topic_id: id },
                label: Msg::AreaClientRelay,
                current: area == Area::ClientRelay,
                control,
            }
        }
    }
}

#[component]
pub(crate) fn WorkspaceNav(
    model: NavModel,
    identity: SignedInWire,
    control: NavControl,
) -> Element {
    let t = use_text();
    let signed_in_as = match identity.handle {
        Some(handle) => t.get(Msg::IdentitySignedInAs(handle)),
        None => t.get(Msg::IdentitySignedIn),
    };
    rsx! {
        nav {
            id: "workspace-nav",
            class: if control.is_open() { "workspace-nav workspace-nav--open" } else { "workspace-nav" },
            "data-component": "workspace-nav",
            "aria-label": "{t.get(Msg::NavLabel)}",
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    let mut control = control;
                    control.escape();
                }
            },
            p { class: "workspace-nav__label", "{t.get(Msg::NavWorkspaceGroup)}" }
            ul { class: "workspace-nav__list",
                li {
                    Link {
                        to: Route::Home {},
                        class: "workspace-nav__link",
                        onmounted: move |event: MountedEvent| {
                            let mut control = control;
                            control.first_link.set(Some(event.data()));
                        },
                        onclick: move |_| {
                            let mut control = control;
                            control.after_navigation();
                        },
                        "{t.get(Msg::NavHome)}"
                    }
                    if model.home_current {
                        span { class: "workspace-nav__marker", "{t.get(Msg::NavCurrentLocation)}" }
                    }
                }
                // The settings of the current topic (its sharing defaults and
                // the person's notifications): only with a topic to read them
                // for.
                if let Some(topic) = model.current.clone() {
                    AreaLink {
                        to: Route::SharingSettings { topic_id: topic.id },
                        label: Msg::AreaSharingSettings,
                        current: topic.area == Area::SharingSettings,
                        control,
                    }
                }
            }
            if let Some(topic) = model.current.clone() {
                TopicSection { topic, control }
            }
            div { class: "workspace-nav__identity",
                p { "{signed_in_as}" }
                form { method: "post", action: "/api/logout",
                    ActionControl {
                        id: "sign-out",
                        stays_in_simple: true,
                        label: t.get(Msg::SignOutAction).into_owned(),
                        kind: ActionKind::Secondary,
                        submit: true,
                    }
                }
                LocaleSwitch { return_to: model.return_to.clone() }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_kernel::Uuid;

    fn listed(id: Uuid, title: &str) -> TopicListItemWire {
        TopicListItemWire {
            topic_id: id,
            title: title.to_owned(),
            version: 1,
            cursor: String::new(),
        }
    }

    fn routes_for(id: &str) -> Vec<(Route, Area)> {
        vec![
            (Route::Topic { id: id.into() }, Area::Overview),
            (
                Route::Evidence {
                    topic_id: id.into(),
                },
                Area::Evidence,
            ),
            (
                Route::Understanding {
                    topic_id: id.into(),
                },
                Area::Understanding,
            ),
            (
                Route::Decision {
                    topic_id: id.into(),
                },
                Area::Decision,
            ),
            (
                Route::ImpactReview {
                    topic_id: id.into(),
                },
                Area::Impact,
            ),
            (
                Route::Artifacts {
                    topic_id: id.into(),
                },
                Area::Artifacts,
            ),
            (
                Route::Handoff {
                    topic_id: id.into(),
                },
                Area::Artifacts,
            ),
            (
                Route::Concepts {
                    topic_id: id.into(),
                },
                Area::Concepts,
            ),
            (
                Route::ClientRelay {
                    topic_id: id.into(),
                },
                Area::ClientRelay,
            ),
            (
                Route::SharingSettings {
                    topic_id: id.into(),
                },
                Area::SharingSettings,
            ),
        ]
    }

    #[test]
    fn a_listed_topic_names_its_area_title_and_return_path() {
        let mine = Uuid::from_u128(1);
        let topics = [listed(mine, "Pilot evidence")];
        let id = mine.to_string();
        for (route, area) in routes_for(&id) {
            let model = nav_model(&route, Some(&topics));
            assert_eq!(
                model.current,
                Some(CurrentTopic {
                    id: id.clone(),
                    title: "Pilot evidence".into(),
                    area,
                }),
                "{route}"
            );
            assert_eq!(model.return_to, route.to_string());
            assert!(!model.home_current);
            assert_eq!(model.topic_title().as_deref(), Some("Pilot evidence"));
        }
    }

    #[test]
    fn an_unlisted_missing_or_malformed_topic_gets_one_and_the_same_model() {
        let mine = Uuid::from_u128(0x00ab_cdef);
        let others = Uuid::from_u128(2);
        let topics = [listed(mine, "Pilot evidence")];
        // Positive control: the same list does name a topic it contains.
        let named = nav_model(
            &Route::Topic {
                id: mine.to_string(),
            },
            Some(&topics),
        );
        assert!(named.current.is_some());

        let reference = NavModel {
            current: None,
            home_current: false,
            return_to: "/".into(),
        };
        for id in [
            others.to_string(),
            Uuid::from_u128(3).to_string(),
            "not-a-topic".to_owned(),
            // The same topic in a form the path would not carry.
            mine.to_string().to_uppercase(),
        ] {
            for (route, _) in routes_for(&id) {
                for list in [Some(&topics[..]), Some(&[][..]), None] {
                    let model = nav_model(&route, list);
                    assert_eq!(model, reference, "{route}");
                    assert_eq!(model.topic_title(), None, "{route}");
                }
            }
        }
        // Whether the list is still loading or failed (None) or the topic is
        // simply absent from it, the shell is the same.
        for (route, _) in routes_for(&mine.to_string()) {
            assert_eq!(nav_model(&route, None), reference, "{route}");
        }
    }

    #[test]
    fn home_and_login_name_no_topic_and_return_to_themselves() {
        let topics = [listed(Uuid::from_u128(1), "Pilot evidence")];
        let home = nav_model(&Route::Home {}, Some(&topics));
        assert_eq!(home.current, None);
        assert!(home.home_current);
        assert_eq!(home.return_to, "/");
        let login = nav_model(&Route::Login {}, Some(&topics));
        assert_eq!(login.current, None);
        assert!(!login.home_current);
        assert_eq!(login.return_to, "/login");
    }

    #[test]
    fn an_unknown_address_returns_to_the_home_and_marks_nothing_current() {
        let route = Route::NotFound {
            segments: vec!["topic".into(), "x".into(), "extra".into()],
        };
        let model = nav_model(&route, None);
        assert_eq!(
            model,
            NavModel {
                current: None,
                home_current: false,
                return_to: "/".into(),
            }
        );
    }

    #[test]
    fn moving_between_areas_of_one_topic_starts_a_new_list_read() {
        // A failed read is retried by navigating: every area of a topic is its
        // own trigger, an unchanged address is not, and an address without a
        // topic starts none.
        let areas = routes_for("t");
        let triggers: Vec<Option<String>> = areas
            .iter()
            .map(|(route, _)| list_read_trigger(route, topic_id_of(route)))
            .collect();
        for (index, trigger) in triggers.iter().enumerate() {
            assert!(trigger.is_some());
            for (other, other_trigger) in triggers.iter().enumerate() {
                assert_eq!(index == other, trigger == other_trigger);
            }
        }
        let again = list_read_trigger(&areas[0].0, topic_id_of(&areas[0].0));
        assert_eq!(again, triggers[0]);
        assert_eq!(list_read_trigger(&Route::Home {}, None), None);
    }

    #[test]
    fn every_topic_route_has_an_area_and_a_topic_id_and_no_other_route_does() {
        for (route, area) in routes_for("t") {
            assert_eq!(Area::of(&route), Some(area));
            assert_eq!(topic_id_of(&route), Some("t"));
        }
        for route in [
            Route::Home {},
            Route::Login {},
            Route::NotFound {
                segments: Vec::new(),
            },
        ] {
            assert_eq!(Area::of(&route), None);
            assert_eq!(topic_id_of(&route), None);
        }
    }

    #[test]
    fn the_settings_link_is_in_the_workspace_group_and_marks_its_place() {
        let mine = Uuid::from_u128(1);
        let topics = vec![listed(mine, "Pilot evidence")];
        let render = |path: &str| {
            crate::test_support::render_routed_with_topics(
                path,
                ideapot_wire::UiLocale::En,
                Some(SignedInWire {
                    handle: Some("tracer_owner".into()),
                }),
                Some(topics.clone()),
            )
        };
        let nav_of = |html: &str| -> String {
            let start = html.find("<nav").expect("the navigation");
            html[start..start + html[start..].find("</nav>").expect("its end")].to_owned()
        };
        let link = format!("href=\"/topics/{mine}/sharing-settings\"");
        let tag_of = |nav: &str| -> String {
            let at = nav.find(&link).expect("the settings link");
            nav[at..at + nav[at..].find('>').expect("its tag")].to_owned()
        };
        let settings = nav_of(&render(&format!("/topics/{mine}/sharing-settings")));
        // The workspace group (before the current topic's areas) holds it,
        // the topic's area lists do not.
        let topic_at = settings.find("Current topic").expect("the topic section");
        let (workspace, areas) = settings.split_at(topic_at);
        assert!(workspace.contains(&link), "{settings}");
        assert!(workspace.contains(">Settings</a>"), "{settings}");
        assert!(!areas.contains(&link), "{settings}");
        // It is the one current place, in text and in `aria-current`.
        assert!(
            tag_of(&settings).contains("aria-current=\"page\""),
            "{settings}"
        );
        assert_eq!(
            settings.matches("aria-current=\"page\"").count(),
            1,
            "{settings}"
        );
        assert_eq!(
            settings.matches("Current location").count(),
            1,
            "{settings}"
        );
        // Positive control: on another screen of the topic it is there and
        // not current.
        let overview = nav_of(&render(&format!("/topic/{mine}")));
        assert!(!tag_of(&overview).contains("aria-current"), "{overview}");
        assert_eq!(
            overview.matches("aria-current=\"page\"").count(),
            1,
            "{overview}"
        );
        // Without a current topic there are no settings to open.
        let home = nav_of(&render("/"));
        assert!(!home.contains("sharing-settings"), "{home}");
        assert!(!home.contains(">Settings</a>"), "{home}");
    }

    /// The shell's list of the topic `shown` while the frame refuses `refused`,
    /// drawn as the title the shell would name.
    #[component]
    fn ListHarness(shown: Uuid, refused: Option<Uuid>) -> Element {
        use_context_provider(|| SeededTopicList(vec![listed(shown, "Pilot evidence")]));
        let refused = use_signal(|| refused.map(|id| id.to_string()));
        use_context_provider(|| RefusedTopic(refused));
        let route = Route::Concepts {
            topic_id: shown.to_string(),
        };
        let topics = use_topic_list(&route, Some(shown.to_string()));
        let title = nav_model(&route, topics.as_deref())
            .topic_title()
            .unwrap_or_default();
        rsx! { p { "title={title}" } }
    }

    #[test]
    fn a_topic_whose_frame_shows_its_refusal_is_not_listed_while_the_list_still_holds_it() {
        let render = |refused: Option<Uuid>| {
            let mut vdom = VirtualDom::new_with_props(
                ListHarness,
                ListHarnessProps {
                    shown: Uuid::from_u128(1),
                    refused,
                },
            );
            vdom.rebuild_in_place();
            dioxus_ssr::render(&vdom)
        };
        // The list holds the topic, the frame refuses it: no title.
        assert_eq!(render(Some(Uuid::from_u128(1))), "<p>title=</p>");
        // Positive controls: no refusal, or another topic's, names it.
        assert_eq!(render(None), "<p>title=Pilot evidence</p>");
        assert_eq!(
            render(Some(Uuid::from_u128(2))),
            "<p>title=Pilot evidence</p>"
        );
    }
}
