//! Structural accessibility and keyflow SSR tests for the application shell,
//! home and the topic's ten content screens. The xtask `a11y_shell_keyflow`
//! gate runs this suite with the server feature. The previous generation's
//! `Shell` and palette tests live in `legacy_shell_tests`.

use std::cell::Cell;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{SignedInWire, TopicListItemWire};

use crate::i18n::UiLocale;
use crate::routes::Route;
use crate::test_support::{render_routed, render_routed_with_topics, RoutedApp, RoutedAppProps};

fn owner() -> Option<SignedInWire> {
    Some(SignedInWire {
        handle: Some("tracer_owner".to_owned()),
    })
}

fn render_at(path: &str, locale: UiLocale, identity: Option<SignedInWire>) -> String {
    render_routed(path, locale, identity)
}

fn render_topic_home() -> String {
    render_at("/", UiLocale::En, owner())
}

/// The strings the previous generation's chrome rendered: theme toggle, the
/// `⌘K` trigger, the palette dialog and its commands.
const RETIRED_CHROME: [&str; 5] = [
    "Toggle light/dark theme",
    "command-palette-trigger",
    "⌘K",
    "role=\"dialog\"",
    "Go to DAG",
];

fn occurrences(html: &str, needle: &str) -> usize {
    html.matches(needle).count()
}

#[test]
fn a11y_shell_keyflow_signed_in_frame() {
    let html = render_at("/", UiLocale::En, owner());
    // The first focusable element is the skip link, before the navigation.
    let first_link = html.find("<a ").expect("a link");
    let skip = html.find("class=\"skip-link\"").expect("skip link");
    assert!(first_link < skip + 20, "the skip link is the first anchor");
    let skip_tag_end = html[skip..].find('>').expect("tag end") + skip;
    assert!(
        html[skip..skip_tag_end].contains("href=\"#main-content\""),
        "{html}"
    );
    assert!(html.contains("Skip to main content"));
    let nav = html.find("<nav").expect("workspace navigation");
    assert!(skip < nav, "the skip link precedes the navigation");
    assert!(
        html.contains("aria-label=\"Workspace and topic\""),
        "{html}"
    );
    // The skip link's target is a focusable non-landmark wrapper around exactly
    // one `main` and the page's one level-one heading.
    let target = html.find("id=\"main-content\"").expect("skip target");
    let target_tag_end = html[target..].find('>').expect("tag end") + target;
    assert!(
        html[target..target_tag_end].contains("tabindex=\"-1\""),
        "{html}"
    );
    assert!(!html[target..target_tag_end].contains("<main"));
    assert_eq!(occurrences(&html, "<main"), 1, "{html}");
    assert_eq!(occurrences(&html, "<h1"), 1, "{html}");
    assert!(html.contains("role=\"status\""), "status region");
    // Home is the current location, in text as well as in `aria-current`.
    assert!(html.contains("aria-current=\"page\""), "{html}");
    assert!(html.contains("Current location"), "{html}");
}

#[test]
fn a11y_shell_keyflow_identity_and_sign_out() {
    let html = render_at("/", UiLocale::En, owner());
    assert!(html.contains("Signed in as tracer_owner"), "{html}");
    assert!(html.contains("method=\"post\""), "{html}");
    assert!(html.contains("action=\"/api/logout\""), "{html}");
    assert!(html.contains("Sign out"), "{html}");
    // The sign-out form is the nav's, apart from the language form.
    let logout = html.find("action=\"/api/logout\"").expect("logout form");
    let nav_end = html.find("</nav>").expect("nav closes");
    assert!(logout < nav_end, "sign-out lives in the navigation");

    let unnamed = render_at("/", UiLocale::En, Some(SignedInWire { handle: None }));
    assert!(unnamed.contains("Signed in"), "{unnamed}");
    assert!(!unnamed.contains("Signed in as"), "{unnamed}");
    assert!(unnamed.contains("Sign out"), "{unnamed}");
}

#[test]
fn a11y_shell_keyflow_signed_out_frame() {
    // Positive control: the signed-in frame has everything the signed-out one lacks.
    let signed_in = render_at("/", UiLocale::En, owner());
    assert!(signed_in.contains("<nav") && signed_in.contains("Sign out"));

    // The sign-in screen is the signed-out frame even when a session exists.
    for identity in [None, owner()] {
        let html = render_at("/login", UiLocale::En, identity);
        assert!(!html.contains("<nav"), "{html}");
        assert!(!html.contains("Sign out"), "{html}");
        assert!(!html.contains("tracer_owner"), "{html}");
        assert!(html.contains("class=\"app-bar\""), "{html}");
        assert!(html.contains("IdeaPot"), "{html}");
        assert!(html.contains("Display language: English"), "{html}");
        assert!(html.contains("Skip to main content"), "{html}");
        assert_eq!(occurrences(&html, "<main"), 1, "{html}");
    }
}

#[test]
fn a11y_shell_keyflow_no_retired_chrome() {
    // Positive control: the previous generation's chrome does render all five.
    let retired = crate::legacy_shell_tests::render_retired_chrome();
    for text in RETIRED_CHROME {
        assert!(retired.contains(text), "positive control lacks {text:?}");
    }
    for html in [
        render_at("/", UiLocale::En, owner()),
        render_at("/login", UiLocale::En, None),
        render_at("/no-such-page", UiLocale::En, owner()),
        render_at("/no-such-page", UiLocale::En, None),
        render_at("/topic/some-id", UiLocale::En, owner()),
    ] {
        for text in RETIRED_CHROME {
            assert!(!html.contains(text), "{text:?} in {html}");
        }
        assert!(!html.contains("role=\"dialog\""));
    }
}

#[test]
fn a11y_shell_keyflow_topic_home_landmarks() {
    let html = render_topic_home();
    assert!(html.contains("<main"), "S-01 home missing <main> landmark");
    assert!(html.contains("<h1"), "S-01 home missing h1 heading");
    assert!(html.contains("Topics"), "S-01 home missing title");
    assert!(
        html.contains("data-hydrated=\"false\""),
        "S-01 home missing hydration marker"
    );
}

#[test]
fn a11y_shell_keyflow_topic_home_controls() {
    let html = render_topic_home();
    for label in [
        "Open a topic",
        "Title",
        "Purpose",
        "Open topic",
        "Your topics",
    ] {
        assert!(html.contains(label), "S-01 home missing {label:?}");
    }
    assert!(
        html.contains("<button"),
        "Open topic must be a keyboard-accessible button"
    );
    // A signed-in person is not offered the sign-in screen.
    assert!(!html.contains("href=\"/login\""), "{html}");
    // Positive control: the renderer writes a link to the sign-in address in
    // exactly the form the assertion above looks for.
    let control = dioxus_ssr::render_element(rsx! {
        a { href: "/login", "x" }
    });
    assert!(control.contains("href=\"/login\""), "{control}");
}

#[test]
fn a11y_shell_keyflow_topic_home_reports_loading_state() {
    let html = render_topic_home();
    assert!(
        html.contains("role=\"status\""),
        "S-01 home missing loading status"
    );
    assert!(
        html.contains("Loading topics"),
        "S-01 home missing loading copy"
    );
}

#[test]
fn a11y_shell_keyflow_not_found() {
    for path in [
        "/no-such-page",
        "/session/x",
        "/session/8c9a8f4c-5b0a-4c63-9d1f-000000000000",
        "/topic/",
        "/topics/x/unknown",
    ] {
        let route: Route = path.parse().expect("every address parses");
        assert!(matches!(route, Route::NotFound { .. }), "{path}");
    }
    // Positive controls: real addresses still reach their own routes.
    assert!(matches!("/".parse::<Route>(), Ok(Route::Home {})));
    assert!(matches!("/login".parse::<Route>(), Ok(Route::Login {})));
    assert!(matches!(
        "/topic/x".parse::<Route>(),
        Ok(Route::Topic { .. })
    ));

    for identity in [owner(), None] {
        let english = render_at("/no-such-page", UiLocale::En, identity.clone());
        for text in [
            "Page not found",
            "This address does not lead to a page in IdeaPot.",
            "Go to the home page",
        ] {
            assert!(english.contains(text), "{text:?} in {english}");
        }
        let korean = render_at("/no-such-page", UiLocale::Ko, identity);
        for text in [
            "페이지를 찾을 수 없음",
            "이 주소에는 IdeaPot 화면이 없습니다.",
            "공간 홈으로 가기",
        ] {
            assert!(korean.contains(text), "{text:?} in {korean}");
        }
        assert!(!korean.contains("Page not found"), "{korean}");
        for html in [&english, &korean] {
            for internal in ["Route did not match", "Failed to parse", "Attempted"] {
                assert!(!html.contains(internal), "{internal:?} in {html}");
            }
            // The address is not echoed back.
            assert!(!html.contains("no-such-page"), "{html}");
            assert_eq!(occurrences(html, "<main"), 1);
            assert_eq!(occurrences(html, "<h1"), 1);
        }
    }
    // A signed-in unknown address has the navigation, and Home is not current.
    let signed_in = render_at("/no-such-page", UiLocale::En, owner());
    assert!(signed_in.contains("<nav"), "{signed_in}");
    assert!(!signed_in.contains("aria-current=\"page\""), "{signed_in}");
    assert!(
        signed_in.contains("name=\"return_to\" value=\"/\""),
        "{signed_in}"
    );
}

thread_local! {
    static THROWER_RAN: Cell<bool> = const { Cell::new(false) };
}

const THROWN: &str = "secret-internal-detail";

/// A screen whose render fails with a message that must never be shown.
#[component]
fn Thrower() -> Element {
    THROWER_RAN.with(|ran| ran.set(true));
    Err(RenderError::from(std::io::Error::other(THROWN)))
}

#[component]
fn Fine() -> Element {
    rsx! { p { "a screen that renders" } }
}

/// What the harness page renders: a screen that fails (`fails`), or one that
/// fails only while `by_route` holds the sign-in address.
#[derive(Clone, Copy)]
struct BodyCase {
    fails: bool,
    by_route: Option<Signal<Route>>,
}

/// A router of its own, so the error screen's links have the router they have
/// in the product.
#[derive(Routable, Clone, PartialEq)]
enum BodyRoute {
    #[route("/")]
    BodyPage {},
}

#[component]
fn BodyPage() -> Element {
    let case = use_context::<BodyCase>();
    let control = crate::workspace_nav::use_nav_control();
    let (route, fails) = match case.by_route {
        Some(route) => (route(), matches!(route(), Route::Login {})),
        None => (Route::Home {}, case.fails),
    };
    rsx! {
        crate::app_shell::ShellBody { control, route,
            if fails {
                Thrower {}
            } else {
                Fine {}
            }
        }
    }
}

#[component]
fn BodyHarness(locale: UiLocale, fails: bool) -> Element {
    use_context_provider(|| locale);
    use_context_provider(|| BodyCase {
        fails,
        by_route: None,
    });
    rsx! { Router::<BodyRoute> {} }
}

fn render_body(locale: UiLocale, fails: bool) -> String {
    let mut vdom = VirtualDom::new_with_props(BodyHarness, BodyHarnessProps { locale, fails });
    vdom.rebuild_in_place();
    // A failure inside the boundary marks it dirty; the next pass renders the
    // fallback in its place.
    vdom.render_immediate_to_vec();
    dioxus_ssr::render(&vdom)
}

#[test]
fn a11y_shell_keyflow_error_boundary() {
    // Positive control: without a failure the screen renders and no error screen does.
    let fine = render_body(UiLocale::En, false);
    assert!(fine.contains("a screen that renders"), "{fine}");
    assert!(!fine.contains("This screen could not be shown"), "{fine}");
    assert!(!THROWER_RAN.with(Cell::get));

    let english = render_body(UiLocale::En, true);
    assert!(THROWER_RAN.with(Cell::get), "the failing screen ran");
    for text in [
        "This screen could not be shown",
        "Something unexpected stopped this screen. Try again, or go to the home page.",
        "Try again",
        "Go to the home page",
    ] {
        assert!(english.contains(text), "{text:?} in {english}");
    }
    let korean = render_body(UiLocale::Ko, true);
    // The whole screen, in order, as catalog sentences.
    assert_eq!(
        visible_text(between(
            &korean,
            "<main",
            "</main>"
        )),
        "이 화면을 보여 줄 수 없습니다 예기치 않은 문제로 이 화면이 멈췄습니다. 다시 시도하거나 공간 홈으로 가세요. 다시 시도 공간 홈으로 가기"
    );
    for html in [&english, &korean] {
        assert!(!html.contains(THROWN), "the error text is shown: {html}");
        assert!(!html.contains("Render aborted"), "{html}");
        // The boundary sits inside the skip link's target.
        assert!(html.contains("id=\"main-content\""), "{html}");
    }
    // No English catalog sentence leaks into the Korean screen.
    for text in [
        "This screen could not be shown",
        "Something unexpected stopped this screen",
        "Try again",
        "Go to the home page",
    ] {
        assert!(!korean.contains(text), "{text:?} in {korean}");
    }
}

/// The rendered text of an HTML fragment, tags removed, whitespace collapsed.
fn visible_text(html: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => {
                in_tag = true;
                text.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

thread_local! {
    static ROUTE_SIGNAL: Cell<Option<Signal<Route>>> = const { Cell::new(None) };
}

/// A screen that fails only at one address, like a body with a bug in one screen.
#[component]
fn RouteHarness() -> Element {
    use_context_provider(|| UiLocale::En);
    let route = use_signal(|| Route::Login {});
    ROUTE_SIGNAL.with(|slot| slot.set(Some(route)));
    use_context_provider(|| BodyCase {
        fails: false,
        by_route: Some(route),
    });
    rsx! { Router::<BodyRoute> {} }
}

#[test]
fn a11y_shell_keyflow_leaving_a_failed_screen_clears_the_error_screen() {
    let mut vdom = VirtualDom::new(RouteHarness);
    vdom.rebuild_in_place();
    vdom.render_immediate_to_vec();
    let failed = dioxus_ssr::render(&vdom);
    assert!(
        failed.contains("This screen could not be shown"),
        "{failed}"
    );
    assert!(!failed.contains("a screen that renders"), "{failed}");
    // Navigating (the Home link, a navigation link) changes the address: the
    // next screen renders, not the old error screen.
    let mut route = ROUTE_SIGNAL.with(Cell::take).expect("the harness ran");
    vdom.in_scope(ScopeId::APP, || route.set(Route::Home {}));
    vdom.render_immediate_to_vec();
    vdom.render_immediate_to_vec();
    let moved = dioxus_ssr::render(&vdom);
    assert!(moved.contains("a screen that renders"), "{moved}");
    assert!(!moved.contains("This screen could not be shown"), "{moved}");
}

/// The status the shell commits while rendering `path` for an HTTP request.
async fn committed_status(path: &str, fails: bool) -> dioxus::fullstack::StatusCode {
    let request = dioxus::fullstack::http::Request::builder()
        .uri(path)
        .body(())
        .expect("request");
    let (parts, ()) = request.into_parts();
    let context = dioxus::fullstack::FullstackContext::new(parts);
    context
        .clone()
        .scope(async move {
            let mut vdom = if fails {
                VirtualDom::new_with_props(
                    BodyHarness,
                    BodyHarnessProps {
                        locale: UiLocale::En,
                        fails: true,
                    },
                )
            } else {
                VirtualDom::new_with_props(
                    RoutedApp,
                    RoutedAppProps {
                        path: path.to_owned(),
                        locale: UiLocale::En,
                        identity: None,
                        topics: None,
                        refusal: None,
                        mode: None,
                    },
                )
            };
            vdom.rebuild_in_place();
            if fails {
                // The boundary that caught a failure re-renders as the fallback.
                vdom.render_immediate_to_vec();
            }
            let _ = dioxus_ssr::render(&vdom);
        })
        .await;
    context.current_http_status().status
}

#[tokio::test(flavor = "current_thread")]
async fn a11y_shell_keyflow_http_status() {
    use dioxus::fullstack::StatusCode;
    // Positive controls: ordinary screens keep the default status.
    assert_eq!(committed_status("/login", false).await, StatusCode::OK);
    assert_eq!(committed_status("/", false).await, StatusCode::OK);
    assert_eq!(
        committed_status("/no-such-page", false).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        committed_status("/session/x", false).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        committed_status("/anything", true).await,
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

fn listed(id: Uuid, title: &str) -> TopicListItemWire {
    TopicListItemWire {
        topic_id: id,
        title: title.to_owned(),
        version: 1,
        cursor: String::new(),
    }
}

fn shell_at(path: &str, topics: &[TopicListItemWire]) -> String {
    render_routed_with_topics(path, UiLocale::En, owner(), Some(topics.to_vec()))
}

fn between<'a>(html: &'a str, open: &str, close: &str) -> &'a str {
    let start = html
        .find(open)
        .unwrap_or_else(|| panic!("{open:?} in {html}"));
    let end = html[start..]
        .find(close)
        .map(|offset| start + offset)
        .unwrap_or_else(|| panic!("{close:?} after {open:?}"));
    &html[start..end]
}

const MAIN_FLOW: [&str; 4] = [
    "Overview",
    "Evidence and claims",
    "Understanding and stance",
    "Decision",
];
const OTHER_AREAS: [&str; 4] = ["Impact", "Artifacts", "Concepts", "Client relay"];
/// The routes the topic frame wraps: its own refusal and loading screens
/// stand in for them, so the shell adds no area heading.
const FRAME_PATTERNS: [&str; 10] = [
    "/topic/{}",
    "/topics/{}/evidence",
    "/topics/{}/understanding",
    "/topics/{}/decision",
    "/topics/{}/concepts",
    "/topics/{}/impact",
    "/topics/{}/artifacts",
    "/topics/{}/handoff",
    "/topics/{}/client-relay",
    "/topics/{}/sharing-settings",
];

#[test]
fn a11y_shell_keyflow_main_flow_links_are_routes_and_exactly_one_is_current() {
    let mine = Uuid::from_u128(0xabc);
    let id = mine.to_string();
    let topics = [listed(mine, "Pilot evidence")];
    let flow = [
        (format!("/topic/{id}"), "Overview"),
        (format!("/topics/{id}/evidence"), "Evidence and claims"),
        (
            format!("/topics/{id}/understanding"),
            "Understanding and stance",
        ),
        (format!("/topics/{id}/decision"), "Decision"),
    ];
    for (path, current) in &flow {
        let html = shell_at(path, &topics);
        let nav = nav_of(&html);
        assert_eq!(
            occurrences(nav, "aria-current=\"page\""),
            1,
            "{path}: {nav}"
        );
        for (link, name) in &flow {
            // Every link of the main flow is the area's own path, no fragment.
            let tag = between(nav, &format!("href=\"{link}\""), ">");
            assert_eq!(
                tag.contains("aria-current=\"page\""),
                name == current,
                "{path}: {name}: {nav}"
            );
        }
        assert!(!nav.contains(&format!("/topic/{id}#")), "{path}: {nav}");
    }
}

#[test]
fn a11y_shell_keyflow_the_frames_routes_show_one_and_the_same_unavailable_screen() {
    let someone_elses = Uuid::from_u128(0xdef).to_string();
    let mine = Uuid::from_u128(0xabc);
    let topics = [listed(mine, "Pilot evidence")];
    let refused = |path: &str| {
        crate::test_support::render_refused(path, UiLocale::En, owner(), Some(topics.to_vec()))
    };
    let bodies: Vec<String> = FRAME_PATTERNS
        .iter()
        .map(|pattern| {
            let html = refused(&pattern.replace("{}", &someone_elses));
            assert_eq!(occurrences(&html, "<h1"), 1, "{pattern}: {html}");
            between(&html, "id=\"main-content\"", "</main>").to_owned()
        })
        .collect();
    // A real coded refusal: the unavailable screen, the same on every route,
    // naming neither the topic nor the id.
    assert!(bodies[0].contains("Topic unavailable"), "{}", bodies[0]);
    assert!(!bodies[0].contains("Pilot evidence") && !bodies[0].contains(&someone_elses));
    // Met on arrival the refusal is the page's first content, no alert: only
    // a refusal replacing the shown topic is (`refusal::use_refusal_announced`).
    assert!(!bodies[0].contains("role=\"alert\""), "{}", bodies[0]);
    for body in &bodies[1..] {
        assert_eq!(body, &bodies[0]);
    }
    // Positive control: an accessible topic that is not refused shows no
    // unavailable screen on any of the frame's routes and names its title.
    for pattern in FRAME_PATTERNS {
        let html = shell_at(&pattern.replace("{}", &mine.to_string()), &topics);
        assert!(!html.contains("Topic unavailable"), "{pattern}: {html}");
        assert!(html.contains("Pilot evidence"), "{pattern}");
    }
}

/// What the topic frame told the shell at `path` (the topic it shows its
/// refusal of), with the list holding the topic: the shell's `RefusedTopic`
/// after the first render, found on the one scope that provides it.
fn refused_told_to_the_shell(
    path: &str,
    topics: &[TopicListItemWire],
    refusal: Option<crate::refusal::Refusal>,
) -> Option<String> {
    use crate::context_header::RefusedTopic;
    let mut vdom = VirtualDom::new_with_props(
        RoutedApp,
        RoutedAppProps {
            path: path.to_owned(),
            locale: UiLocale::En,
            identity: owner(),
            topics: Some(topics.to_vec()),
            refusal,
            mode: None,
        },
    );
    vdom.rebuild_in_place();
    let runtime = vdom.runtime();
    let provided: Vec<RefusedTopic> = (0..4096)
        .map(ScopeId)
        .filter(|scope| vdom.get_scope(*scope).is_some())
        .filter_map(|scope| runtime.has_context::<RefusedTopic>(scope))
        .collect();
    assert_eq!(provided.len(), 1, "{path}: the shell provides it once");
    vdom.in_runtime(|| provided[0].0.peek().clone())
}

#[test]
fn a11y_shell_keyflow_the_frame_tells_the_shell_the_topic_it_refuses() {
    // The list read again after a removal has not answered yet: it still holds
    // the topic while the frame shows a coded refusal. The frame tells the
    // shell in the render that shows the refusal, so the shell's list
    // (`use_topic_list`) names the topic nowhere.
    let mine = Uuid::from_u128(0xabc);
    let id = mine.to_string();
    let topics = [listed(mine, "Pilot evidence")];
    for pattern in FRAME_PATTERNS {
        let path = pattern.replace("{}", &id);
        assert_eq!(
            refused_told_to_the_shell(
                &path,
                &topics,
                Some(crate::refusal::Refusal::TopicUnavailable)
            ),
            Some(id.clone()),
            "{path}"
        );
        // Positive control: an accessible topic is refused to no one.
        assert_eq!(
            refused_told_to_the_shell(&path, &topics, None),
            None,
            "{path}"
        );
    }
}

#[test]
fn a11y_shell_keyflow_accessible_topic_names_area_title_and_header() {
    let mine = Uuid::from_u128(0xabc);
    let id = mine.to_string();
    let topics = [listed(mine, "Pilot evidence")];
    let surfaces = [
        (format!("/topic/{id}"), "Overview"),
        (format!("/topics/{id}/evidence"), "Evidence and claims"),
        (
            format!("/topics/{id}/understanding"),
            "Understanding and stance",
        ),
        (format!("/topics/{id}/decision"), "Decision"),
        (format!("/topics/{id}/impact"), "Impact"),
        (format!("/topics/{id}/artifacts"), "Artifacts"),
        (format!("/topics/{id}/handoff"), "Artifacts"),
        (format!("/topics/{id}/concepts"), "Concepts"),
        (format!("/topics/{id}/client-relay"), "Client relay"),
        (format!("/topics/{id}/sharing-settings"), "Settings"),
    ];
    for (path, area) in &surfaces {
        let html = shell_at(path, &topics);
        let nav = nav_of(&html);
        assert!(nav.contains("Current topic"), "{path}: {nav}");
        assert!(nav.contains("Pilot evidence"), "{path}: {nav}");
        for name in MAIN_FLOW.iter().chain(&OTHER_AREAS) {
            assert!(nav.contains(name), "{path}: {name} in {nav}");
        }
        assert!(nav.contains("Main flow") && nav.contains("Other areas"));
        // The header names the area and the topic; its title is the page's one h1.
        let header = between(&html, "data-component=\"context-header\"", "</header>");
        assert!(header.contains(area), "{path}: {header}");
        assert!(header.contains("<h1"), "{path}: {header}");
        assert!(header.contains("Pilot evidence"), "{path}: {header}");
        assert_eq!(occurrences(&html, "<h1"), 1, "{path}");
        // The language form returns to the same surface.
        assert!(
            html.contains(&format!("name=\"return_to\" value=\"{path}\"")),
            "{path}: {html}"
        );
    }
    // The overview is the one current place, in text and in `aria-current`.
    let overview = shell_at(&surfaces[0].0, &topics);
    let nav = nav_of(&overview);
    assert_eq!(occurrences(nav, "aria-current=\"page\""), 1, "{nav}");
    assert_eq!(occurrences(nav, "Current location"), 1, "{nav}");
    // The handoff screen shows the artifacts area; the link says so itself.
    let handoff = shell_at(&format!("/topics/{id}/handoff"), &topics);
    let nav = nav_of(&handoff);
    assert_eq!(occurrences(nav, "aria-current=\"page\""), 1, "{nav}");
    assert_eq!(occurrences(nav, "Current location"), 1, "{nav}");
    let artifacts_tag = between(nav, &format!("href=\"/topics/{id}/artifacts\""), ">");
    assert!(artifacts_tag.contains("aria-current=\"page\""), "{nav}");
    // The settings are the workspace group's one place: the only current
    // link, in text and in `aria-current`, is the settings address.
    let sharing = shell_at(&format!("/topics/{id}/sharing-settings"), &topics);
    let nav = nav_of(&sharing);
    assert_eq!(occurrences(nav, "aria-current=\"page\""), 1, "{nav}");
    assert_eq!(occurrences(nav, "Current location"), 1, "{nav}");
    let settings_tag = between(nav, &format!("href=\"/topics/{id}/sharing-settings\""), ">");
    assert!(settings_tag.contains("aria-current=\"page\""), "{nav}");
}

/// 12.25 S5: the stylesheet may put the folded navigation toggle on the
/// header's first row, but the DOM (and so the Tab order) stays toggle,
/// header, screen; the header's controls are in its one bar, the work mode
/// last, all before `main`.
#[test]
fn a11y_shell_keyflow_the_toggle_the_header_and_its_bar_keep_their_order() {
    let id = Uuid::from_u128(7);
    let topics = [listed(id, "Pilot evidence")];
    for path in [format!("/topic/{id}"), format!("/topics/{id}/decision")] {
        let html = shell_at(&path, &topics);
        let order = [
            "id=\"nav-toggle\"",
            "data-component=\"context-header\"",
            "<h1",
            "class=\"context-header__bar\"",
            "id=\"work-mode-switch\"",
            "</header>",
            "id=\"main-content\"",
        ]
        .map(|needle| {
            assert_eq!(occurrences(&html, needle), 1, "{path} {needle}: {html}");
            html.find(needle).unwrap()
        });
        assert!(
            order.windows(2).all(|pair| pair[0] < pair[1]),
            "{path}: {order:?}"
        );
    }
    // Counter case: a screen without a topic has no header and no bar; its
    // work mode stands alone, still after the toggle and before `main`.
    let home = shell_at("/", &topics);
    assert!(!home.contains("context-header"), "{home}");
    let toggle = home.find("id=\"nav-toggle\"").unwrap();
    let mode = home.find("id=\"work-mode\"").unwrap();
    assert!(toggle < mode && mode < home.find("id=\"main-content\"").unwrap());
}

#[test]
fn a11y_shell_keyflow_unlisted_topics_get_one_and_the_same_shell() {
    let mine = Uuid::from_u128(0xabc);
    let topics = [listed(mine, "Pilot evidence")];
    // Positive control: the listed topic is named by the same shell.
    let named = shell_at(&format!("/topic/{mine}"), &topics);
    assert!(named.contains("Pilot evidence") && named.contains("context-header"));

    let someone_elses = Uuid::from_u128(0xdef).to_string();
    let missing = Uuid::from_u128(0x123).to_string();
    for pattern in FRAME_PATTERNS {
        let shells: Vec<String> = [&someone_elses, &missing, "not-a-topic"]
            .into_iter()
            .map(|id| shell_at(&pattern.replace("{}", id), &topics))
            .collect();
        for (html, id) in shells.iter().zip([&someone_elses, &missing, "not-a-topic"]) {
            assert!(!html.contains("Pilot evidence"), "{pattern}: {html}");
            assert!(!html.contains("context-header"), "{pattern}: {html}");
            let nav = nav_of(html);
            for absent in ["Current topic", "Main flow", "Other areas"] {
                assert!(!nav.contains(absent), "{pattern}: {absent} in {nav}");
            }
            assert!(!nav.contains(id), "{pattern}: the id is in the navigation");
            // The language form never returns to the unlisted address.
            assert!(
                html.contains("name=\"return_to\" value=\"/\""),
                "{pattern}: {html}"
            );
            assert!(!html.contains(&format!("value=\"{}\"", pattern.replace("{}", id))));
        }
        // The three navigations are the same markup.
        assert_eq!(nav_of(&shells[0]), nav_of(&shells[1]), "{pattern}");
        assert_eq!(nav_of(&shells[0]), nav_of(&shells[2]), "{pattern}");
    }
    // No list at all (loading, failed or never read) is the same shell again.
    let loading = render_at(&format!("/topic/{mine}"), UiLocale::En, owner());
    assert!(!loading.contains("Pilot evidence") && !loading.contains("context-header"));
    assert_eq!(
        nav_of(&loading),
        nav_of(&shell_at(&format!("/topic/{someone_elses}"), &topics))
    );
}

fn nav_of(html: &str) -> &str {
    between(html, "<nav", "</nav>")
}

#[test]
fn the_work_mode_region_is_outside_main_once_per_page() {
    use crate::{test_support::render_routed_in, work_mode::WorkMode};
    let mut first = None;
    for path in std::iter::once("/".to_owned())
        .chain(std::iter::once("/no-such-path".to_owned()))
        .chain(
            FRAME_PATTERNS
                .iter()
                .map(|path| path.replace("{}", &Uuid::from_u128(777).to_string())),
        )
    {
        let html = render_routed_in(&path, UiLocale::En, owner(), Some(WorkMode::Simple));
        assert_eq!(
            html.matches("id=\"work-mode\"").count(),
            1,
            "{path}: {html}"
        );
        assert!(
            html.find("id=\"work-mode\"").unwrap() < html.find("id=\"main-content\"").unwrap(),
            "{html}"
        );
        assert!(
            !html.contains("data-component=\"context-header\""),
            "{html}"
        );
        let mode = between(&html, "id=\"work-mode\"", "</div>");
        if let Some(first) = &first {
            assert_eq!(mode, first, "{path}");
        } else {
            first = Some(mode.to_owned());
        }
        assert!(
            crate::test_support::repeated_ids(&html).is_empty(),
            "{html}"
        );
    }
}

#[test]
fn the_signed_out_frame_has_no_work_mode() {
    use crate::{test_support::render_routed_in, work_mode::WorkMode};
    let full = render_routed_in("/", UiLocale::En, owner(), Some(WorkMode::Simple));
    assert!(full.contains("id=\"work-mode\""), "{full}");
    for identity in [None, owner()] {
        let html = render_routed_in("/login", UiLocale::En, identity, Some(WorkMode::Simple));
        assert!(!html.contains("id=\"work-mode\""), "{html}");
        assert!(html.contains("한국어로 보기"), "{html}");
        assert!(html.contains(">Sign in</button>"), "{html}");
    }
}

#[test]
fn the_home_offers_no_topic_form_in_the_simple_view() {
    use crate::{test_support::render_routed_in, work_mode::WorkMode};
    let full = render_routed_in("/", UiLocale::En, owner(), Some(WorkMode::Full));
    assert!(full.contains(">Open a topic</button>"), "{full}");
    let html = render_routed_in("/", UiLocale::En, owner(), Some(WorkMode::Simple));
    assert!(!html.contains(">Open a topic</button>"), "{html}");
    assert!(html.contains("id=\"open-topic-form\""), "{html}");
    assert!(html.contains("class=\"write-region\" hidden"), "{html}");
    assert!(html.contains("Your topics"), "{html}");
}

// The content layer uses real components and applied reads; the route layer
// retains the server's loading screen and checks its surrounding landmarks.
#[derive(Debug)]
struct HtmlElement<'a> {
    tag: &'a str,
    attributes: Vec<(&'a str, String)>,
    parent: Option<usize>,
    text: String,
    line: usize,
}

impl HtmlElement<'_> {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find_map(|(key, value)| (*key == name).then_some(value.as_str()))
    }

    fn focusable(&self) -> bool {
        match self.tag {
            "a" => self.attr("href").is_some(),
            "input" => self.attr("type") != Some("hidden"),
            "button" | "select" | "textarea" | "summary" => true,
            _ => false,
        }
    }
}

fn unescape_html(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find(';') else {
            break;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            _ => entity
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|n| n.parse().ok()))
                .and_then(char::from_u32),
        };
        if let Some(character) = decoded {
            result.push(character);
        } else {
            result.push_str(&rest[..=end]);
        }
        rest = &rest[end + 1..];
    }
    result.push_str(rest);
    result
}

/// Scan SSR tags without splitting on a `>` inside a quoted attribute, and
/// retain source lines rather than inventing DOM positions for diagnostics.
fn html_elements(html: &str) -> Vec<HtmlElement<'_>> {
    let mut elements: Vec<HtmlElement<'_>> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut offset = 0;
    let mut line = 1;
    while offset < html.len() {
        let rest = &html[offset..];
        if rest.starts_with("<!--") {
            let length = rest.find("-->").map_or(rest.len(), |end| end + 3);
            line += rest[..length].matches('\n').count();
            offset += length;
            continue;
        }
        if !rest.starts_with('<') {
            let length = rest.find('<').unwrap_or(rest.len());
            if let Some(parent) = stack.last() {
                elements[*parent]
                    .text
                    .push_str(&unescape_html(&rest[..length]));
            }
            line += rest[..length].matches('\n').count();
            offset += length;
            continue;
        }
        let mut quote = None;
        let end = rest
            .char_indices()
            .skip(1)
            .find_map(|(index, character)| {
                if let Some(delimiter) = quote {
                    if character == delimiter {
                        quote = None;
                    }
                } else if matches!(character, '"' | '\'') {
                    quote = Some(character);
                } else if character == '>' {
                    return Some(index);
                }
                None
            })
            .expect("complete SSR tag");
        let inside = &rest[1..end];
        if let Some(close) = inside.strip_prefix('/') {
            let tag = close.trim();
            if let Some(at) = stack.iter().rposition(|index| elements[*index].tag == tag) {
                stack.truncate(at);
            }
        } else if !inside.starts_with('!') {
            let name_end = inside
                .find(|c: char| c.is_ascii_whitespace() || c == '/')
                .unwrap_or(inside.len());
            let tag = &inside[..name_end];
            let mut attributes = Vec::new();
            let mut remaining = &inside[name_end..];
            loop {
                remaining = remaining.trim_start();
                if remaining.is_empty() || remaining == "/" {
                    break;
                }
                let key_end = remaining
                    .find(|c: char| c.is_ascii_whitespace() || matches!(c, '=' | '/'))
                    .unwrap_or(remaining.len());
                let key = &remaining[..key_end];
                assert!(!key.is_empty(), "attribute in {inside}");
                remaining = remaining[key_end..].trim_start();
                let value = if let Some(after_equals) = remaining.strip_prefix('=') {
                    remaining = after_equals.trim_start();
                    if remaining.starts_with(['"', '\'']) {
                        let delimiter = remaining.as_bytes()[0] as char;
                        remaining = &remaining[1..];
                        let value_end = remaining.find(delimiter).expect("closed SSR attribute");
                        let value = unescape_html(&remaining[..value_end]);
                        remaining = &remaining[value_end + 1..];
                        value
                    } else {
                        let value_end = remaining
                            .find(char::is_whitespace)
                            .unwrap_or(remaining.len());
                        let value = unescape_html(&remaining[..value_end]);
                        remaining = &remaining[value_end..];
                        value
                    }
                } else {
                    String::new()
                };
                attributes.push((key, value));
            }
            let index = elements.len();
            elements.push(HtmlElement {
                tag,
                attributes,
                parent: stack.last().copied(),
                text: String::new(),
                line,
            });
            if !inside.ends_with('/')
                && !matches!(
                    tag,
                    "area"
                        | "base"
                        | "br"
                        | "col"
                        | "embed"
                        | "hr"
                        | "img"
                        | "input"
                        | "link"
                        | "meta"
                        | "param"
                        | "source"
                        | "track"
                        | "wbr"
                )
            {
                stack.push(index);
            }
        }
        line += rest[..=end].matches('\n').count();
        offset += end + 1;
    }
    elements
}

fn has_text(elements: &[HtmlElement<'_>], index: usize) -> bool {
    elements[index].attr("aria-hidden") != Some("true")
        && (!elements[index].text.trim().is_empty()
            || elements
                .iter()
                .enumerate()
                .any(|(child, element)| element.parent == Some(index) && has_text(elements, child)))
}

fn has_name(elements: &[HtmlElement<'_>], index: usize) -> bool {
    let element = &elements[index];
    element
        .attr("aria-label")
        .is_some_and(|name| !name.trim().is_empty())
        || element.attr("aria-labelledby").is_some_and(|ids| {
            ids.split_whitespace().any(|id| {
                elements.iter().enumerate().any(|(target, candidate)| {
                    candidate.attr("id") == Some(id) && has_text(elements, target)
                })
            })
        })
        || (element.tag == "button" && has_text(elements, index))
}

/// Match xtask's innermost CSS-rule parser, limited to the DESIGN registry.
fn focus_rule_classes(css: &str) -> std::collections::BTreeSet<String> {
    let Some((_, registry)) = css.split_once("/* @design-components begin */") else {
        return Default::default();
    };
    let registry = registry
        .split_once("/* @design-components end */")
        .map_or(registry, |(body, _)| body);
    let mut plain = String::with_capacity(registry.len());
    let mut rest = registry;
    while let Some(start) = rest.find("/*") {
        plain.push_str(&rest[..start]);
        rest = rest[start..]
            .find("*/")
            .map_or("", |end| &rest[start + end + 2..]);
    }
    plain.push_str(rest);
    plain
        .split('}')
        .filter_map(|chunk| chunk.rsplit_once('{'))
        .filter(|(_, body)| body.contains("outline: var(--ds-space-focus-width)"))
        .flat_map(|(selectors, _)| selectors.split(','))
        .filter_map(|selector| selector.trim().strip_suffix(":focus-visible"))
        .filter_map(|selector| selector.split_whitespace().last())
        .filter_map(|target| target.strip_prefix('.'))
        .map(str::to_owned)
        .collect()
}

fn focusable_classes(html: &str) -> std::collections::BTreeSet<String> {
    html_elements(html)
        .iter()
        .filter(|element| element.focusable())
        .flat_map(|element| element.attr("class").unwrap_or_default().split_whitespace())
        .map(str::to_owned)
        .collect()
}

fn structure_problems(html: &str, routed: bool) -> Vec<String> {
    static FOCUS: std::sync::LazyLock<std::collections::BTreeSet<String>> =
        std::sync::LazyLock::new(|| {
            focus_rule_classes(include_str!("../../../style/tailwind.css"))
        });
    structure_problems_with_focus(html, routed, &FOCUS)
}

fn structure_problems_with_focus(
    html: &str,
    routed: bool,
    focus: &std::collections::BTreeSet<String>,
) -> Vec<String> {
    let elements = html_elements(html);
    let mut problems = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    let mut previous_heading = 0;
    for (index, element) in elements.iter().enumerate() {
        let mut report = |rule, detail: String| {
            problems.push(format!("line {} {rule} {detail}", element.line));
        };
        if let Some(id) = element.attr("id") {
            if !ids.insert(id) {
                report("A1", format!("duplicate id {id}"));
            }
        }
        for attribute in [
            "aria-describedby",
            "aria-labelledby",
            "aria-controls",
            "for",
        ] {
            for id in element
                .attr(attribute)
                .unwrap_or_default()
                .split_whitespace()
            {
                if !elements.iter().any(|target| target.attr("id") == Some(id)) {
                    report("A2", format!("{attribute} references missing id {id}"));
                }
            }
        }
        if element.tag == "button" && !has_name(&elements, index) {
            report("A3", "button has no name".into());
        }
        if matches!(element.tag, "input" | "select" | "textarea")
            && element.attr("type") != Some("hidden")
            && !has_name(&elements, index)
            && !element.attr("id").is_some_and(|id| {
                elements.iter().enumerate().any(|(label, candidate)| {
                    candidate.tag == "label"
                        && candidate.attr("for") == Some(id)
                        && has_text(&elements, label)
                })
            })
        {
            report("A4", format!("{} has no label", element.tag));
        }
        if element
            .attr("tabindex")
            .and_then(|value| value.parse::<i32>().ok())
            .is_some_and(|value| value > 0)
        {
            report("A5", "positive tabindex".into());
        }
        if let Some(level) = element
            .tag
            .strip_prefix('h')
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|level| (1..=6).contains(level))
        {
            if previous_heading > 0 && level > previous_heading + 1 {
                report(
                    "A6",
                    format!("heading skips h{previous_heading} to h{level}"),
                );
            }
            previous_heading = level;
        }
        if element.focusable()
            && !element
                .attr("class")
                .unwrap_or_default()
                .split_whitespace()
                .any(|class| focus.contains(class))
        {
            report(
                "A8",
                format!("{} has no DESIGN focus-visible class", element.tag),
            );
        }
    }
    if routed {
        let headings = elements
            .iter()
            .filter(|element| element.tag == "h1")
            .count();
        if headings != 1 {
            problems.push(format!("line 1 A6 expected one h1, found {headings}"));
        }
        let mains = elements
            .iter()
            .filter(|element| element.tag == "main")
            .count();
        if mains != 1 {
            problems.push(format!("line 1 A7 expected one main, found {mains}"));
        }
        if !elements.iter().any(|element| {
            element.tag == "nav"
                && element
                    .attr("aria-label")
                    .is_some_and(|label| !label.trim().is_empty())
        }) {
            problems.push("line 1 A7 missing named navigation".into());
        }
        if !elements
            .iter()
            .any(|element| element.attr("id") == Some("main-content"))
            || !elements
                .iter()
                .any(|element| element.tag == "a" && element.attr("href") == Some("#main-content"))
        {
            problems.push("line 1 A7 missing skip link or main-content target".into());
        }
    }
    problems
}

#[test]
fn a11y_shell_keyflow_structure_check_rejects_planted_violations() {
    let good = "<a class='skip-link' href='#main-content'>Skip</a>\n<nav aria-label='Workspace'></nav><main id='main-content'><h1>Topic</h1><h2 id='heading'>Area</h2><label for='entry'>Name</label><input class='input-control__field' id='entry'><button class='action-control' aria-describedby='heading'>Save</button></main>";
    assert!(structure_problems(good, true).is_empty());
    for (html, clean, expected) in [
        (
            "<p id='same'>One</p>\n<p id='same'>Two</p>",
            "<p id='same'>One</p>\n<p id='other'>Two</p>",
            "line 2 A1 duplicate id same",
        ),
        (
            "<p>One</p>\n<p aria-describedby='missing'>Two</p>",
            "<p id='missing'>One</p>\n<p aria-describedby='missing'>Two</p>",
            "line 2 A2 aria-describedby references missing id missing",
        ),
        (
            "<p>One</p>\n<button class='action-control'></button>",
            "<p>One</p>\n<button class='action-control'>Save</button>",
            "line 2 A3 button has no name",
        ),
        (
            "<p>One</p>\n<input class='input-control__field'>",
            "<p>One</p>\n<input class='input-control__field' aria-label='Name'>",
            "line 2 A4 input has no label",
        ),
        (
            "<p>One</p>\n<p tabindex='1'>Two</p>",
            "<p>One</p>\n<p tabindex='0'>Two</p>",
            "line 2 A5 positive tabindex",
        ),
        (
            "<h1>One</h1>\n<h3>Three</h3>",
            "<h1>One</h1>\n<h2>Two</h2>",
            "line 2 A6 heading skips h1 to h3",
        ),
        (
            "<p>One</p>\n<button>Save</button>",
            "<p>One</p>\n<button class='action-control'>Save</button>",
            "line 2 A8 button has no DESIGN focus-visible class",
        ),
    ] {
        assert_eq!(structure_problems(html, false), [expected], "{html}");
        assert!(structure_problems(clean, false).is_empty(), "{clean}");
    }
    let two_h1 = good.replace("<h2 id='heading'>Area</h2>", "<h1 id='heading'>Area</h1>");
    assert_eq!(
        structure_problems(&two_h1, true),
        ["line 1 A6 expected one h1, found 2"]
    );
    let no_nav = good.replace("<nav aria-label='Workspace'></nav>", "");
    assert_eq!(
        structure_problems(&no_nav, true),
        ["line 1 A7 missing named navigation"]
    );
    for (html, expected) in [
        (
            good.replace("<main ", "<div ").replace("</main>", "</div>"),
            "line 1 A7 expected one main, found 0",
        ),
        (
            good.replace("</main>", "</main><main></main>"),
            "line 1 A7 expected one main, found 2",
        ),
        (
            good.replace("href='#main-content'", "href='#elsewhere'"),
            "line 1 A7 missing skip link or main-content target",
        ),
        (
            good.replace("id='main-content'", "id='elsewhere'"),
            "line 1 A7 missing skip link or main-content target",
        ),
    ] {
        assert_eq!(structure_problems(&html, true), [expected], "{html}");
        assert!(structure_problems(good, true).is_empty());
    }
    for attribute in ["aria-labelledby", "aria-controls", "for"] {
        let html = format!("<p {attribute}='missing'>Text</p>");
        assert_eq!(
            structure_problems(&html, false),
            [format!(
                "line 1 A2 {attribute} references missing id missing"
            )]
        );
        let clean = format!("<p id='target'>Label</p><p {attribute}='target'>Text</p>");
        assert!(structure_problems(&clean, false).is_empty(), "{clean}");
    }
    assert!(structure_problems(
        "<!-- <button> --><label for='a&amp;b'>A &gt; B</label><input id='a&amp;b' class='input-control__field'><button class='action-control' aria-label='A > B'></button><input type='hidden'>",
        false,
    ).is_empty());
    assert!(
        structure_problems_with_focus(good, true, &Default::default())
            .iter()
            .any(|problem| problem.contains("A8"))
    );
    assert!(focus_rule_classes("").is_empty());
    assert_eq!(
        focusable_classes(good),
        ["action-control", "input-control__field", "skip-link"]
            .map(str::to_owned)
            .into_iter()
            .collect()
    );
}

fn topic_screen_reads() -> crate::test_support::FrameReads {
    use crate::artifacts::tests::{artifacts, draft, official};
    use ideapot_wire::artifact::DraftStandingWire;
    use ideapot_wire::client_relay::{
        ClientAnswerWire, ClientChannelWire, ClientContextCandidatesWire, ClientQuestionStatusWire,
        ClientQuestionWire, ClientRelayWire,
    };
    use ideapot_wire::concept::{ConceptWire, ConceptsWire, MeaningVersionWire, MeaningWire};
    use ideapot_wire::delivery::{
        HandoffCandidateWire, HandoffCandidatesWire, HandoffExportRecordWire, HandoffItemWire,
    };
    use ideapot_wire::execution::{
        ExecutionStateWire, ExecutionWire, ExecutionsWire, ReversibilityWire, RoundStatusWire,
    };
    use ideapot_wire::understanding::{KeyQuestionWire, TopicUnderstandingWire};
    use ideapot_wire::{NotificationDeliveryWire, NotificationSettingsWire, SharingPolicyWire};

    let topic_id = Uuid::from_u128(7);
    crate::test_support::FrameReads {
        understanding: Some(TopicUnderstandingWire {
            schema_version: 1,
            topic_id,
            topic_version: 5,
            read_at_micros: 0,
            key_questions: vec![KeyQuestionWire {
                question_id: Uuid::from_u128(80),
                question: "Which folders are in the pilot?".into(),
                posed_by: "owner".into(),
                posed_at_micros: 0,
            }],
            my_checks: vec![],
            my_stances: vec![],
            shared_stances: vec![],
            my_key_questions: None,
        }),
        agreement: Some(crate::topic_screen_tests::agreement_with_premises(&[1, 2])),
        concepts: Some(ConceptsWire {
            schema_version: 1,
            topic_version: 5,
            read_at_micros: 0,
            candidate_snapshot: 1,
            concepts: vec![ConceptWire {
                concept: 1,
                term: "Pilot folder".into(),
                recorded_by: "owner".into(),
                meanings: vec![MeaningWire {
                    meaning: 1,
                    current: MeaningVersionWire {
                        version: 1,
                        text: "A folder included in the pilot.".into(),
                        recorded_by: "owner".into(),
                        reason: None,
                        sources: vec![],
                        correction_impact: None,
                    },
                    previous: vec![],
                }],
            }],
            material_candidates: vec![],
            statement_candidates: vec![],
            relations: vec![],
            links: vec![],
            link_snapshot: 1,
            target_snapshot: 1,
            target_candidates: vec![],
        }),
        impact: Some(crate::impact_review::tests::review(
            None,
            vec![crate::impact_review::tests::full(9)],
        )),
        executions: Some(ExecutionsWire {
            schema_version: 1,
            topic_version: 5,
            read_at_micros: 0,
            current_official_version: Some(1),
            viewer_may_register: true,
            assignable: vec!["owner".into()],
            executions: vec![ExecutionWire {
                number: 1,
                version: 1,
                name: "Run the pilot".into(),
                description: "Archive the pilot folders.".into(),
                assignee: "owner".into(),
                registered_by: "owner".into(),
                registered_at_micros: 0,
                official_version: 1,
                reversibility: ReversibilityWire::Reversible,
                treated_as_irreversible: false,
                state: ExecutionStateWire::NotJudged,
                completed: false,
                progress: vec![],
                round: 1,
                round_status: RoundStatusWire::NotStated,
                pending_reason: None,
                judges: vec![],
                held: vec![],
                viewer_may_record_progress: true,
                allowed_judgments: vec![],
                judgment_request: None,
            }],
        }),
        artifacts: Some(artifacts(
            Some(official()),
            vec![draft(1, DraftStandingWire::Current)],
        )),
        handoff: Some(HandoffCandidatesWire {
            schema_version: 1,
            topic_version: 5,
            read_at_micros: 0,
            items: vec![HandoffCandidateWire {
                item: HandoffItemWire::OfficialRecord {
                    official_version: 1,
                },
                title: "Pilot official record".into(),
                lineage: "The team's official wording.".into(),
                note: None,
            }],
            records: vec![HandoffExportRecordWire {
                export: 1,
                context_version: 5,
                item_count: 1,
                exported_by: "owner".into(),
                exported_at_micros: 0,
                target: "Implementation agent".into(),
                purpose: "Build the pilot".into(),
                items: vec!["Pilot official record".into()],
                bundle_sha256: "ab".repeat(32),
                delivery: None,
                item_refs: vec![],
                redelivers: None,
                redelivered_as: vec![],
                comparison: None,
            }],
            records_total: 1,
            records_unavailable: false,
        }),
        client_relay: Some(ClientRelayWire {
            schema_version: 1,
            topic_version: 5,
            read_at_micros: 0,
            questions: vec![ClientQuestionWire {
                question: 1,
                text: "Does the pilot include this folder?".into(),
                author: "owner".into(),
                topic_version: 5,
                posed_at_micros: 0,
                status: ClientQuestionStatusWire::AnswerRecorded,
                answers: vec![ClientAnswerWire {
                    statement: 1,
                    quote: "Include the pilot folder.".into(),
                    speaker: "Client".into(),
                    channel: ClientChannelWire::Email,
                    source_time_micros: 0,
                    recorder: "owner".into(),
                    topic_version: 5,
                    recorded_at_micros: 0,
                    context_change: None,
                    interpretations: vec![],
                    corrections: vec![],
                    superseded_by: None,
                    supersedes: None,
                }],
                relays: vec![],
                no_responses: vec![],
            }],
            context_targets: ClientContextCandidatesWire::default(),
            opinions: vec![],
            official: None,
            result_relays: vec![],
            latest_client_review: None,
            review_evidence_candidates: vec![],
        }),
        sharing_policy: Some(SharingPolicyWire {
            workspace_default: Some("Only me".into()),
            topic_default: None,
            effective_default: Some("Only me".into()),
            source: Some("Workspace".into()),
            can_edit: true,
        }),
        notifications: Some(NotificationSettingsWire {
            expert_requests: NotificationDeliveryWire::Immediate,
            changes_affecting_me: NotificationDeliveryWire::DailySummary,
        }),
        ..Default::default()
    }
}

/// The page without the original download's address (the one record address
/// AD-8 lets a screen carry, S2 (a)): exactly an `href` attribute whose value
/// is `/api/topics/{topic}/materials/{material}/original`, with the version
/// query when there is one. The same address in any other attribute, or any
/// other route of the API in an `href`, stays.
fn without_original_hrefs(html: &str, topic: &Uuid) -> String {
    let prefix = format!(" href=\"/api/topics/{topic}/materials/");
    let mut kept = String::new();
    let mut rest = html;
    while let Some(at) = rest.find(&prefix) {
        let after = &rest[at + prefix.len()..];
        // The material, `/original`, the optional version, the closing quote.
        let close = after
            .get(..36)
            .zip(after.get(36..))
            .and_then(|(material, tail)| {
                let value = &tail[..tail.find('"')?];
                let original = value.strip_prefix("/original")?;
                (crate::test_support::has_uuid(material) && original_value_is_exact(original))
                    .then_some(36 + value.len() + 1)
            });
        match close {
            Some(close) => {
                kept.push_str(&rest[..at]);
                rest = &after[close..];
            }
            None => {
                kept.push_str(&rest[..at + prefix.len()]);
                rest = after;
            }
        }
    }
    kept.push_str(rest);
    kept
}

/// What follows `/original` inside the quotes: nothing, or `?version=` and
/// digits.
fn original_value_is_exact(rest: &str) -> bool {
    rest.is_empty()
        || rest
            .strip_prefix("?version=")
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Every identifier the page names beyond the topic's own and the original
/// download's address (the two named exceptions of AD-8: no record id is in
/// the DOM).
fn record_uuids(html: &str, topic: &Uuid) -> Vec<String> {
    let rest = without_original_hrefs(html, topic).replace(&topic.to_string(), "topic");
    rest.as_bytes()
        .windows(36)
        .filter(|window| crate::test_support::has_uuid(&String::from_utf8_lossy(window)))
        .map(|window| String::from_utf8_lossy(window).into_owned())
        .collect()
}

/// The topic of the screens' fixture with one record of every kind the
/// workbench names: a material with an original to download, a claim citing
/// it, an objection to that claim citing it, and an invariant.
fn topic_screen_workbench() -> ideapot_wire::workbench::TopicWorkbenchWire {
    use crate::form::tests::fixtures;
    use ideapot_wire::workbench::{MaterialCitationWire, MaterialVersionWire, ObjectionWire};
    let mut data = crate::topic_screen_tests::e2_wire();
    let mut material = fixtures::material(30, "Public memo", 2);
    material.has_original = true;
    material.can_share = true;
    material.can_revise = true;
    material.can_withdraw = true;
    material.can_report_access_lost = true;
    material.versions = (1..=2)
        .map(|version| MaterialVersionWire {
            version,
            recorded_by: "owner".into(),
            recorded_at_micros: 0,
            reason: None,
            extraction: None,
            extraction_reason: None,
            has_original: true,
            online_issue: None,
        })
        .collect();
    data.materials = vec![material];
    let cites = |version| MaterialCitationWire {
        material_id: Uuid::from_u128(30),
        version,
    };
    data.claims[0].evidence = vec![cites(1)];
    data.claims[0].objections = vec![ObjectionWire {
        objection_id: Uuid::from_u128(40),
        version: 1,
        status: "Reviewing".into(),
        raised_by: "reviewer".into(),
        raised_at_micros: 0,
        cited_evidence: Some(cites(2)),
        inaccessible_evidence_count: 0,
        reason: "Because".into(),
        positions: vec![],
        resolutions: vec![],
        correction: None,
    }];
    data.invariants = vec![fixtures::invariant(50, 1)];
    data
}

fn assert_topic_screen(area: crate::test_support::TopicArea, sentinel: &str) {
    use crate::test_support::{render_topic_area, TopicRender};
    let focus = focus_rule_classes(include_str!("../../../style/tailwind.css"));
    assert!(!focus.is_empty(), "DESIGN focus registry must not be empty");
    let workbench = topic_screen_workbench();
    let topic = workbench.topic_id;
    // No record identifier is in the page (AD-8): every record the
    // workbench names (a claim, an objection, an invariant, a material and
    // the relation) is named by its pseudonym, on every screen of the topic,
    // closed and expanded, in both languages.
    for locale in [UiLocale::En, UiLocale::Ko] {
        for expanded in [false, true] {
            let html = crate::test_support::render_topic_area(
                area,
                workbench.clone(),
                topic_screen_reads(),
                locale,
                crate::test_support::TopicRender {
                    expanded,
                    ..Default::default()
                },
            );
            assert!(
                record_uuids(&html, &topic).is_empty(),
                "{area:?}/{locale:?}/{expanded}: {:?}",
                record_uuids(&html, &topic)
            );
            // Positive control: the evidence screen does carry the original's
            // download address, the one exception the scan removes.
            if area == crate::test_support::TopicArea::Evidence {
                assert!(html.contains("/api/topics/"), "{html}");
            }
        }
    }
    // Controls of the scan: a planted identifier is found; the topic's own
    // and exactly the original download's `href` (with or without the
    // version) are not; the same address in another attribute, or another
    // route of the API in an `href`, is.
    let planted = Uuid::from_u128(0x5eed_0000_0000_0000_0000_0000_0000_0001);
    let found = vec![planted.to_string()];
    let api = format!("/api/topics/{topic}/materials/{planted}");
    for (page, expected) in [
        (format!("<li id=\"claim-{planted}\"></li>"), found.clone()),
        (
            format!("<a href=\"/topics/{topic}/evidence\">x</a>"),
            vec![],
        ),
        (
            format!("<a class=\"l\" href=\"{api}/original\" download>o</a>"),
            vec![],
        ),
        (
            format!("<a href=\"{api}/original?version=1\" download>o</a>"),
            vec![],
        ),
        (
            format!("<a data-href=\"{api}/original\">o</a>"),
            found.clone(),
        ),
        (
            format!("<a data-original=\"{api}/original\">o</a>"),
            found.clone(),
        ),
        (format!("<a href=\"{api}/preview\">o</a>"), found.clone()),
        (
            format!("<a href=\"{api}/original/other\">o</a>"),
            found.clone(),
        ),
        (
            format!("<a href=\"{api}/original?version=x\">o</a>"),
            found.clone(),
        ),
        (
            format!("<a href=\"{api}/original\" title=\"{planted}\">o</a>"),
            found.clone(),
        ),
    ] {
        assert_eq!(record_uuids(&page, &topic), expected, "{page}");
    }
    for locale in [UiLocale::En, UiLocale::Ko] {
        let mut closed = None;
        for expanded in [false, true] {
            let html = render_topic_area(
                area,
                crate::topic_screen_tests::e2_wire(),
                topic_screen_reads(),
                locale,
                TopicRender {
                    expanded,
                    ..Default::default()
                },
            );
            assert!(
                html.contains(sentinel),
                "{area:?}/{locale:?}/{expanded}: content fixture missing: {html}"
            );
            let problems = structure_problems(&html, false);
            assert!(
                problems.is_empty(),
                "{area:?}/{locale:?}/{expanded}: {problems:#?}\n{html}"
            );
            let classes = focusable_classes(&html);
            assert!(
                !classes.is_empty(),
                "{area:?}: no focusable controls were rendered"
            );
            let openers = html_elements(&html)
                .iter()
                .filter(|element| {
                    element.tag == "button" && element.attr("aria-expanded") == Some("false")
                })
                .count();
            if expanded {
                assert_eq!(
                    openers, 0,
                    "{area:?}: an authoring form stayed closed: {html}"
                );
                assert!(
                    html_elements(&html)
                        .iter()
                        .filter(|element| element.tag == "details")
                        .all(|element| element.attr("open").is_some()),
                    "{area:?}: closed native disclosure"
                );
                if closed.is_some_and(|count| count > 0) {
                    assert!(
                        html.contains("aria-expanded=\"true\""),
                        "{area:?}: expansion was vacuous"
                    );
                }
            } else {
                closed = Some(openers);
            }
        }
    }
}

#[test]
fn a11y_shell_keyflow_topic_screen_overview() {
    assert_topic_screen(crate::test_support::TopicArea::Overview, "Claim 1");
}

#[test]
fn a11y_shell_keyflow_topic_screen_evidence() {
    assert_topic_screen(crate::test_support::TopicArea::Evidence, "Claim 1");
}

#[test]
fn a11y_shell_keyflow_topic_screen_understanding() {
    assert_topic_screen(
        crate::test_support::TopicArea::Understanding,
        "Which folders are in the pilot?",
    );
}

#[test]
fn a11y_shell_keyflow_topic_screen_decision() {
    assert_topic_screen(crate::test_support::TopicArea::Decision, "Pilot");
}

#[test]
fn a11y_shell_keyflow_topic_screen_concepts() {
    assert_topic_screen(crate::test_support::TopicArea::Concepts, "Pilot folder");
}

#[test]
fn a11y_shell_keyflow_topic_screen_impact() {
    assert_topic_screen(crate::test_support::TopicArea::Impact, "Run the pilot");
}

#[test]
fn a11y_shell_keyflow_topic_screen_artifacts() {
    assert_topic_screen(
        crate::test_support::TopicArea::Artifacts,
        "Archive folders monthly.",
    );
}

#[test]
fn a11y_shell_keyflow_topic_screen_handoff() {
    assert_topic_screen(crate::test_support::TopicArea::Handoff, "Build the pilot");
}

#[test]
fn a11y_shell_keyflow_topic_screen_client_relay() {
    assert_topic_screen(
        crate::test_support::TopicArea::ClientRelay,
        "Include the pilot folder.",
    );
}

#[test]
fn a11y_shell_keyflow_topic_screen_settings() {
    assert_topic_screen(
        crate::test_support::TopicArea::Settings,
        "notification-settings",
    );
}

#[test]
fn a11y_shell_keyflow_topic_screen_routes() {
    let id = Uuid::from_u128(7);
    let topics = vec![listed(id, "Pilot evidence")];
    for locale in [UiLocale::En, UiLocale::Ko] {
        for pattern in FRAME_PATTERNS {
            let path = pattern.replace("{}", &id.to_string());
            let html = render_routed_with_topics(&path, locale, owner(), Some(topics.clone()));
            let problems = structure_problems(&html, true);
            assert!(
                problems.is_empty(),
                "{path}/{locale:?}: {problems:#?}\n{html}"
            );
            assert_eq!(
                occurrences(nav_of(&html), "aria-current=\"page\""),
                1,
                "{path}: {html}"
            );
            assert!(
                html.contains("context-header"),
                "{path}: missing topic header"
            );
        }
    }
}

#[derive(Clone, PartialEq, Props)]
struct SignedInFrameProps {
    /// The panel's flag.
    open: bool,
    /// Whether the frame shows an accessible topic (its header facts).
    topic_shown: bool,
}

#[component]
fn SignedInFrameHarness(props: SignedInFrameProps) -> Element {
    use crate::context_header::{ContentView, Freshness, HeaderFacts, TopicContext};
    let facts = props.topic_shown.then(|| HeaderFacts {
        topic_id: Uuid::from_u128(7).to_string(),
        purpose: "Ship".to_owned(),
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
        crate::app_shell::SignedInFrame { p { "screen" } }
    }
}

fn signed_in_frame(open: bool, topic_shown: bool) -> String {
    let mut vdom = VirtualDom::new_with_props(
        SignedInFrameHarness,
        SignedInFrameProps { open, topic_shown },
    );
    vdom.rebuild_in_place();
    dioxus_ssr::render(&vdom)
}

/// DESIGN Layout: the frame tells the stylesheet that a topic's private panel
/// is open, so the navigation folds first; closed, or with no topic shown
/// (the flag outlives the topic frame), it is the plain frame.
#[test]
fn the_shell_marks_the_frame_while_the_private_panel_is_open() {
    let open = signed_in_frame(true, true);
    assert!(
        open.contains("<div class=\"app-frame app-frame--assistant-open\">"),
        "{open}"
    );
    assert!(open.contains("<p>screen</p>"), "{open}");
    for (opened, shown) in [(false, true), (true, false), (false, false)] {
        let plain = signed_in_frame(opened, shown);
        assert!(
            plain.contains("<div class=\"app-frame\">"),
            "{opened}/{shown}: {plain}"
        );
        assert!(!plain.contains("app-frame--assistant-open"), "{plain}");
    }
    // The routed shell starts with the panel closed: the plain frame.
    let id = Uuid::from_u128(7);
    let html = shell_at(&format!("/topic/{id}"), &[listed(id, "Pilot evidence")]);
    assert!(html.contains("class=\"app-frame\""), "{html}");
    assert!(!html.contains("app-frame--assistant-open"), "{html}");
}
