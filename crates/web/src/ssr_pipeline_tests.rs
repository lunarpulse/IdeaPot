//! The shell's error screen through dioxus-server's own server-side rendering,
//! configured as production configures it (`ServeConfig::new()`, whose
//! streaming mode is off, so the render waits for the re-rendered boundary
//! before the status is read): a body that fails to render answers HTTP 500 with
//! the complete localized catalog screen, home link included, and never shows
//! the error's own text. The harness mounts the screen under a router, as the
//! product does.

use dioxus::prelude::*;
use dioxus::server::{
    axum::{
        body::{to_bytes, Body},
        http::{header, Request, StatusCode},
        Router,
    },
    DioxusRouterExt, ServeConfig,
};
use tower::ServiceExt;

use crate::i18n::UiLocale;
use crate::routes::Route;

const THROWN: &str = "secret-internal-detail";

#[derive(Clone, Copy)]
struct Fails(bool);

#[component]
fn Thrower() -> Element {
    Err(RenderError::from(std::io::Error::other(THROWN)))
}

#[component]
fn Fine() -> Element {
    rsx! { p { "a screen that renders" } }
}

/// A router of its own, so the error screen's home link has the router it has
/// in the product.
#[derive(Routable, Clone, PartialEq)]
enum PipelineRoute {
    #[route("/")]
    PipelinePage {},
}

#[component]
fn PipelinePage() -> Element {
    let fails = use_context::<Fails>().0;
    let control = crate::workspace_nav::use_nav_control();
    rsx! {
        crate::app_shell::ShellBody { control, route: Route::Home {},
            if fails {
                Thrower {}
            } else {
                Fine {}
            }
        }
    }
}

/// What `App` does for the locale, around the shell's real screen wrapper.
#[component]
fn BodyApp(fails: bool) -> Element {
    let locale: UiLocale = use_server_cached(crate::i18n::request_locale);
    use_context_provider(|| locale);
    use_context_provider(|| Fails(fails));
    rsx! { Router::<PipelineRoute> {} }
}

fn failing() -> Element {
    rsx! { BodyApp { fails: true } }
}

fn fine() -> Element {
    rsx! { BodyApp { fails: false } }
}

async fn get(app: fn() -> Element, cookie: &str) -> (StatusCode, String) {
    // The same render handler and `ServeConfig` as `serve_dioxus_application`;
    // only the static-assets directory (absent in a test) is left out.
    let router = Router::new().serve_api_application(ServeConfig::new(), app);
    let request = Request::builder()
        .uri("/")
        .header(header::ACCEPT, "text/html")
        .header(header::COOKIE, cookie)
        .body(Body::empty())
        .expect("request");
    let response = router.oneshot(request).await.expect("a response");
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    (status, String::from_utf8_lossy(&body).into_owned())
}

/// The text of the screen (`<main …>`), tags removed, whitespace collapsed.
fn screen_text(html: &str) -> String {
    let start = html.find("<main").expect("the error screen's main");
    let end = start + html[start..].find("</main>").expect("main closes");
    let mut text = String::new();
    let mut in_tag = false;
    for ch in html[start..end].chars() {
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

#[tokio::test(flavor = "current_thread")]
async fn a_failing_screen_answers_500_with_the_complete_localized_error_screen() {
    // Positive control: the same pipeline answers 200 for a screen that renders.
    let (status, html) = get(fine, "ip_locale=ko").await;
    assert_eq!(status, StatusCode::OK, "{html}");
    assert!(html.contains("a screen that renders"), "{html}");
    assert!(!html.contains("이 화면을 보여 줄 수 없습니다"), "{html}");

    let (status, korean) = get(failing, "ip_locale=ko").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{korean}");
    let (status, english) = get(failing, "ip_locale=en").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{english}");
    // The whole screen, in order: heading, sentence, retry, home link.
    assert_eq!(
        screen_text(&korean),
        "이 화면을 보여 줄 수 없습니다 예기치 않은 문제로 이 화면이 멈췄습니다. 다시 시도하거나 공간 홈으로 가세요. 다시 시도 공간 홈으로 가기"
    );
    assert_eq!(
        screen_text(&english),
        "This screen could not be shown Something unexpected stopped this screen. Try again, or go to the home page. Try again Go to the home page"
    );
    assert!(korean.contains("href=\"/\""), "the home link: {korean}");
    for html in [&korean, &english] {
        assert!(!html.contains(THROWN), "the error text is shown: {html}");
    }
    assert!(
        !korean.contains("This screen could not be shown"),
        "{korean}"
    );
}

#[component]
fn ModeApp() -> Element {
    let mode = use_server_cached(crate::work_mode::request_work_mode);
    let locale = use_server_cached(crate::i18n::request_locale);
    rsx! {
        crate::test_support::ModeHarness { mode, locale,
            crate::work_mode::WorkModeControl {}
            crate::controls::ActionControl {
                id: "open-topic", label: "Open a topic",
                kind: crate::controls::ActionKind::Primary,
            }
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn the_mode_cookie_selects_the_server_rendered_mode() {
    for (cookie, state, writes) in [
        ("", "Work mode: Full work", true),
        ("ip_work_mode=bogus", "Work mode: Full work", true),
        (
            "ip_work_mode=simple",
            "Work mode: Simple view · read-only",
            false,
        ),
        (
            "ip_locale=ko; ip_work_mode=simple",
            "작업 모드: 간단보기 · 읽기 전용",
            false,
        ),
    ] {
        let (status, html) = get(ModeApp, cookie).await;
        assert_eq!(status, StatusCode::OK, "{html}");
        assert!(html.contains(state), "{html}");
        assert_eq!(html.contains("id=\"open-topic\""), writes, "{html}");
    }
}
