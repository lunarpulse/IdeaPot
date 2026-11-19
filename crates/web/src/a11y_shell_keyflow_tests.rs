//! Structural accessibility and keyflow SSR tests for the application shell and
//! the S-01 page. The xtask `a11y_shell_keyflow` gate runs this suite with the
//! server feature. The previous generation's `Shell` and palette tests live in
//! `legacy_shell_tests`.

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
