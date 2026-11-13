//! Server-side renders of the migrated screens in both languages. They prove
//! that a screen's own text comes from the catalog (no English left in the
//! Korean render), that the refusal screen is identical for every refusal, and
//! that the on-demand form is hidden until opened.

use dioxus::prelude::*;

use crate::i18n::{Msg, Text, UiLocale};
use crate::refusal::{refused, topic_read_refusal, Refusal, TopicReadProblem};
use ideapot_wire::MessageCodeWire;

#[derive(Clone, PartialEq)]
enum Screen {
    Login,
    /// The home, signed in as `tracer_owner`.
    Home,
    /// The whole router at an address, signed in (`true`) or not.
    At(&'static str, bool),
    Problem(Option<Refusal>),
    LoginFailed,
    Topics(Option<Result<Vec<ideapot_wire::TopicListItemWire>, String>>),
    Outcome(Option<crate::home::OpenOutcome>),
    /// The record-claim form of a conditional assumption with three problems.
    ClaimForm,
    /// The sentence beside the claim toggle after a confirmed record.
    Recorded,
    Status(crate::form::FormStatus),
}

#[component]
fn Harness(locale: UiLocale, screen: Screen) -> Element {
    use_context_provider(|| locale);
    match screen {
        Screen::Login => rsx! { crate::login::Login {} },
        Screen::Home => rsx! {
            crate::test_support::RoutedApp {
                path: "/".to_owned(),
                locale,
                identity: tracer_owner(),
            }
        },
        Screen::At(path, signed_in) => rsx! {
            crate::test_support::RoutedApp {
                path: path.to_owned(),
                locale,
                identity: if signed_in { tracer_owner() } else { None },
            }
        },
        Screen::Problem(refusal) => rsx! {
            TopicReadProblem { refusal, onretry: |_| {} }
        },
        Screen::LoginFailed => rsx! { crate::login::LoginBody { failed: true } },
        Screen::Topics(topics) => rsx! { crate::home::TopicsList { topics } },
        Screen::Outcome(outcome) => rsx! { crate::home::OpenOutcomeMessage { outcome } },
        Screen::ClaimForm => {
            use crate::claim_form::{ClaimDraft, ClaimField, RecordClaimFormView};
            use crate::form::{FormStatus, Issue, Issues};
            let draft = ClaimDraft {
                state: crate::workbench::CONDITIONAL_ASSUMPTION.into(),
                ..ClaimDraft::default()
            };
            let issues = Issues::new(vec![
                Issue {
                    field: ClaimField::Condition,
                    message: Msg::ClaimConditionRequired,
                },
                Issue {
                    field: ClaimField::Body,
                    message: Msg::ClaimBodyRequired,
                },
                Issue {
                    field: ClaimField::Form,
                    message: Msg::ClaimFormRequired,
                },
            ]);
            let statements = vec![ideapot_wire::workbench::ClientStatementCandidateWire {
                statement: 1,
                version: 2,
                kind: ideapot_wire::client_relay::ClientStatementKindWire::Answer,
                question: Some(4),
                recorder: "consultant".into(),
                source_time_micros: 86_400_000_000,
                superseded_by: Some(3),
            }];
            rsx! {
                RecordClaimFormView {
                    draft,
                    issues,
                    status: Some(FormStatus::Invalid(3)),
                    busy: false,
                    materials: vec![],
                    statements,
                    onedit: |_| {},
                    onsubmit: |_| {},
                }
            }
        }
        Screen::Recorded => rsx! { crate::claim_record::RecordedOutcome {} },
        Screen::Status(status) => {
            rsx! { crate::form::FormStatusLine { id: "status".to_string(), status: Some(status) } }
        }
    }
}

fn tracer_owner() -> Option<ideapot_wire::SignedInWire> {
    Some(ideapot_wire::SignedInWire {
        handle: Some("tracer_owner".to_owned()),
    })
}

fn render(locale: UiLocale, screen: Screen) -> String {
    let mut vdom = VirtualDom::new_with_props(Harness, HarnessProps { locale, screen });
    vdom.rebuild_in_place();
    dioxus_ssr::render(&vdom)
}

/// The text of the first `<main …>` element (the screen's own content; the
/// application header around it is outside this entry).
fn main_of(html: &str) -> &str {
    let start = html.find("<main").expect("a main landmark");
    let end = html[start..]
        .find("</main>")
        .map(|offset| start + offset)
        .expect("main closes");
    &html[start..end]
}

/// English catalog values that are not expected to be absent from a Korean
/// screen: the product name is the same in both languages.
fn english_values_missing_from(korean_screen: &str) -> Vec<String> {
    let english = Text::new(UiLocale::En);
    let korean = Text::new(UiLocale::Ko);
    Msg::EXAMPLES
        .iter()
        .filter(|msg| !matches!(msg, Msg::ProductName | Msg::LocaleSwitchAction))
        .map(|msg| english.get(msg.clone()).into_owned())
        .filter(|value| value.chars().count() >= 3)
        .filter(|value| korean_screen.contains(value.as_str()))
        // A value both catalogs share (arguments only) is not English text.
        .filter(|value| {
            !Msg::EXAMPLES
                .iter()
                .any(|msg| korean.get(msg.clone()).as_ref() == value.as_str())
        })
        .collect()
}

#[test]
fn login_renders_catalog_english() {
    let html = render(UiLocale::En, Screen::Login);
    for text in [
        "Sign in to IdeaPot",
        "Account handle",
        "Password",
        "Sign in</button>",
    ] {
        assert!(html.contains(text), "{text}: {html}");
    }
    assert!(html.contains("action=\"/api/login\""), "{html}");
    assert!(html.contains("autocomplete=\"username\""), "{html}");
    assert!(html.contains("autocomplete=\"current-password\""), "{html}");
    assert!(html.contains("name=\"handle\""), "{html}");
    assert!(html.contains("name=\"password\""), "{html}");
}

#[test]
fn login_renders_korean() {
    let html = render(UiLocale::Ko, Screen::Login);
    for text in [
        "IdeaPot에 로그인",
        "계정 핸들",
        "비밀번호",
        ">로그인</button>",
    ] {
        assert!(html.contains(text), "{text}: {html}");
    }
    assert_eq!(
        english_values_missing_from(main_of(&html)),
        Vec::<String>::new()
    );
}

#[test]
fn home_renders_catalog_english() {
    let html = render(UiLocale::En, Screen::Home);
    for text in [
        "Topics",
        "Open a topic",
        "Title",
        "Purpose",
        "Open topic",
        "Your topics",
        "Loading topics…",
        "Needs your attention",
        "Display language: English",
        "Opens a new topic in this workspace. The form opens below.",
        "Close the form",
    ] {
        assert!(html.contains(text), "{text}");
    }
    // A signed-in person is not offered the sign-in screen.
    assert!(!html.contains("Sign in"), "{html}");
    assert!(html.contains("role=\"status\""), "{html}");
    assert!(html.contains("data-hydrated=\"false\""), "{html}");
}

#[test]
fn home_renders_korean() {
    let html = render(UiLocale::Ko, Screen::Home);
    let main = main_of(&html);
    for text in [
        "사안",
        "새 사안 열기",
        "제목",
        "목적",
        "사안 열기",
        "내 사안",
        "사안 목록을 불러오는 중…",
        "내게 필요한 행동",
        "행동 항목을 불러오는 중…",
        "양식 닫기",
    ] {
        assert!(main.contains(text), "{text}: {main}");
    }
    // The shell around the screen carries the display-language switch.
    assert!(html.contains("화면 언어: 한국어"), "{html}");
    assert_eq!(english_values_missing_from(main), Vec::<String>::new());
}

#[test]
fn open_topic_form_is_hidden_until_opened() {
    let html = render(UiLocale::En, Screen::Home);
    let form = html
        .find("id=\"open-topic-form\"")
        .map(|start| &html[start..])
        .expect("the form stays in the page");
    let tag_end = form.find('>').expect("tag ends");
    assert!(form[..tag_end].contains("hidden"), "{}", &form[..tag_end]);
    let toggle = html
        .find("id=\"open-topic-toggle\"")
        .map(|start| &html[start..])
        .expect("toggle");
    let toggle = &toggle[..toggle.find('>').expect("tag ends")];
    assert!(toggle.contains("aria-expanded=\"false\""), "{toggle}");
    assert!(
        toggle.contains("aria-controls=\"open-topic-form\""),
        "{toggle}"
    );
    assert!(
        toggle.contains("aria-describedby=\"open-topic-description\""),
        "{toggle}"
    );
}

fn refusal_html(locale: UiLocale, error: &ServerFnError) -> String {
    render(locale, Screen::Problem(topic_read_refusal(error)))
}

#[test]
fn refusal_renders_korean_and_identical_for_denied_missing_malformed() {
    // The real branch results of the topic read: a port NotFound (topic missing),
    // a port Denied, the access check saying no, an unresolvable id and a
    // missing principal. Their messages differ; the screen must not.
    use crate::routes::{topic_read_failure, topic_refused};
    use ideapot_application::PortError;
    let denied = topic_read_failure(PortError::Denied, "topic access");
    let missing = topic_read_failure(PortError::NotFound, "topic");
    let malformed = topic_refused("not found");
    let unauthenticated = topic_refused("unauthenticated");
    for error in [&denied, &missing, &malformed, &unauthenticated] {
        assert!(topic_read_refusal(error).is_some(), "{error}");
    }
    assert_ne!(denied.to_string(), missing.to_string());
    let denied_html = refusal_html(UiLocale::Ko, &denied);
    for other in [&missing, &malformed, &unauthenticated] {
        assert_eq!(denied_html, refusal_html(UiLocale::Ko, other));
    }
    for text in [
        "사안을 열 수 없음",
        "이 사안을 불러올 수 없습니다.",
        "접근할 수 있어야 한다고 생각하면 작업 공간 관리자에게 문의하세요.",
    ] {
        assert!(denied_html.contains(text), "{text}: {denied_html}");
    }
    assert!(!denied_html.contains("<button"), "no retry: {denied_html}");
    assert_eq!(
        english_values_missing_from(main_of(&denied_html)),
        Vec::<String>::new()
    );

    let english = refusal_html(UiLocale::En, &denied);
    for text in [
        "Topic unavailable",
        "This topic could not be loaded.",
        "If you believe you should have access, ask a workspace admin.",
    ] {
        assert!(english.contains(text), "{text}: {english}");
    }
    assert!(!english.contains("Retry topic refresh"), "{english}");
}

#[test]
fn a_transient_failure_offers_a_retry_and_a_refusal_does_not() {
    let transient = ServerFnError::new("topic access unavailable");
    let html = refusal_html(UiLocale::En, &transient);
    assert!(html.contains("Retry topic refresh"), "{html}");
    let html = refusal_html(UiLocale::Ko, &transient);
    assert!(html.contains("사안 다시 불러오기"), "{html}");
}

/// The rendered text, tags removed, whitespace collapsed.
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

#[test]
fn korean_states_show_exactly_the_expected_text() {
    let ko = UiLocale::Ko;
    // Login with the invalid-credentials message.
    assert_eq!(
        visible_text(&render(ko, Screen::LoginFailed)),
        "IdeaPot에 로그인 계정 핸들 또는 비밀번호가 올바르지 않습니다. 다시 시도하세요. 계정 핸들 비밀번호 로그인"
    );
    // Topic list: loading, failed, empty.
    assert_eq!(
        visible_text(&render(ko, Screen::Topics(None))),
        "사안 목록을 불러오는 중…"
    );
    assert_eq!(
        visible_text(&render(ko, Screen::Topics(Some(Err("boom".into()))))),
        "사안 목록을 불러오지 못했습니다."
    );
    assert_eq!(
        visible_text(&render(ko, Screen::Topics(Some(Ok(Vec::new()))))),
        "아직 사안이 없습니다. 사안을 열어 시작하세요."
    );
    // The open-topic outcome: the server's sentence stays as given.
    assert_eq!(
        visible_text(&render(
            ko,
            Screen::Outcome(Some(crate::home::OpenOutcome::Rejected(
                "The title must not be empty".into()
            )))
        )),
        "사안을 열지 못했습니다: The title must not be empty"
    );
    assert_eq!(
        visible_text(&render(
            ko,
            Screen::Outcome(Some(crate::home::OpenOutcome::Unknown))
        )),
        "사안이 열렸는지 확인하지 못했습니다. 다시 사안 열기를 누르면 같은 요청을 보내므로 두 번 열리지 않습니다."
    );
    // Refusal, generic refusal and a transient failure.
    let refused = topic_read_refusal(&refused("not found", MessageCodeWire::TopicUnavailable));
    assert_eq!(
        visible_text(&render(ko, Screen::Problem(refused))),
        "사안을 열 수 없음 이 사안을 불러올 수 없습니다. 접근할 수 있어야 한다고 생각하면 작업 공간 관리자에게 문의하세요."
    );
    assert_eq!(
        visible_text(&render(ko, Screen::Problem(Some(Refusal::Unrecognized)))),
        "사안을 열 수 없음 요청이 거절되었습니다."
    );
    assert_eq!(
        visible_text(&render(ko, Screen::Problem(None))),
        "사안을 열 수 없음 이 사안을 불러올 수 없습니다. 접근할 수 있어야 한다고 생각하면 작업 공간 관리자에게 문의하세요. 사안 다시 불러오기"
    );
}

#[test]
fn the_home_main_in_korean_has_no_english_outside_server_content() {
    let html = render(UiLocale::Ko, Screen::Home);
    assert_eq!(
        visible_text(main_of(&html)),
        "사안 내게 필요한 행동 이 목록은 나만 볼 수 있습니다. 지금 내가 행동할 수 있는 항목을 보여 줍니다. 읽음으로 표시해도 항목은 사라지지 않으며, 여기서는 이해, 입장, 합의를 기록하지 않습니다. 행동 항목을 불러오는 중… 내 사안 사안 목록을 불러오는 중… 새 사안 열기 이 작업 공간에 새 사안을 엽니다. 양식은 아래에 열립니다. 제목 목적 사안 열기 양식 닫기"
    );
}

fn nav_of(html: &str) -> &str {
    let start = html.find("<nav").expect("a navigation");
    let end = html[start..]
        .find("</nav>")
        .map(|offset| start + offset)
        .expect("navigation closes");
    &html[start..end]
}

#[test]
fn the_signed_out_frame_renders_catalog_english() {
    let html = render(UiLocale::En, Screen::At("/login", false));
    for text in [
        "Skip to main content",
        "IdeaPot",
        "Display language: English",
        "한국어로 보기",
    ] {
        assert!(html.contains(text), "{text}: {html}");
    }
    // The switch targets Korean, in Korean, through the locale endpoint.
    assert!(html.contains("action=\"/api/locale\""), "{html}");
    assert!(html.contains("name=\"locale\" value=\"ko\""), "{html}");
    assert!(
        html.contains("name=\"return_to\" value=\"/login\""),
        "{html}"
    );
    assert!(html.contains("lang=\"ko\""), "{html}");
}

#[test]
fn the_signed_out_frame_renders_korean() {
    let html = render(UiLocale::Ko, Screen::At("/login", false));
    for text in [
        "본문으로 건너뛰기",
        "IdeaPot",
        "화면 언어: 한국어",
        "View in English",
    ] {
        assert!(html.contains(text), "{text}: {html}");
    }
    assert!(html.contains("name=\"locale\" value=\"en\""), "{html}");
    assert!(html.contains("lang=\"en\""), "{html}");
    assert_eq!(english_values_missing_from(&html), Vec::<String>::new());
    assert_eq!(
        visible_text(&html),
        "본문으로 건너뛰기 IdeaPot 화면 언어: 한국어 View in English IdeaPot에 로그인 계정 핸들 비밀번호 로그인"
    );
}

#[test]
fn the_signed_in_navigation_renders_catalog_english_and_korean() {
    let english = render(UiLocale::En, Screen::At("/", true));
    assert_eq!(
        visible_text(nav_of(&english)),
        "Workspace Home Current location Signed in as tracer_owner Sign out Display language: English 한국어로 보기"
    );
    assert!(
        english.contains("aria-label=\"Workspace and topic\""),
        "{english}"
    );
    let korean = render(UiLocale::Ko, Screen::At("/", true));
    assert_eq!(
        visible_text(nav_of(&korean)),
        "공간 공간 홈 현재 위치 로그인: tracer_owner 로그아웃 화면 언어: 한국어 View in English"
    );
    assert!(korean.contains("aria-label=\"공간과 사안\""), "{korean}");
    assert!(korean.contains("본문으로 건너뛰기"), "{korean}");
    assert_eq!(english_values_missing_from(&korean), Vec::<String>::new());
}

#[test]
fn the_not_found_screen_renders_exact_sentences_in_both_languages() {
    for signed_in in [true, false] {
        let english = render(UiLocale::En, Screen::At("/no-such-page", signed_in));
        assert_eq!(
            visible_text(main_of(&english)),
            "Page not found This address does not lead to a page in IdeaPot. Go to the home page"
        );
        let korean = render(UiLocale::Ko, Screen::At("/no-such-page", signed_in));
        assert_eq!(
            visible_text(main_of(&korean)),
            "페이지를 찾을 수 없음 이 주소에는 IdeaPot 화면이 없습니다. 공간 홈으로 가기"
        );
        assert_eq!(english_values_missing_from(&korean), Vec::<String>::new());
    }
}

/// The production path: `App` reads the cookie through `request_locale` into
/// its `use_server_cached` provider, for the request the render runs in.
async fn render_app_for_request(cookie_fields: &[&str]) -> String {
    let mut request = dioxus::fullstack::http::Request::builder().uri("/login");
    for field in cookie_fields {
        request = request.header("cookie", *field);
    }
    let (parts, ()) = request.body(()).expect("request").into_parts();
    dioxus::fullstack::FullstackContext::new(parts)
        .scope(async {
            let mut vdom = VirtualDom::new(crate::app::App);
            vdom.rebuild_in_place();
            dioxus_ssr::render(&vdom)
        })
        .await
}

#[tokio::test(flavor = "current_thread")]
async fn the_app_renders_the_locale_of_the_request_cookie() {
    let korean = render_app_for_request(&["ip_session=opaque", "ip_locale=ko"]).await;
    assert!(korean.contains("화면 언어: 한국어"), "{korean}");
    assert!(!korean.contains("Display language: English"), "{korean}");
    let single_field = render_app_for_request(&["ip_session=opaque; ip_locale=ko"]).await;
    assert!(single_field.contains("화면 언어: 한국어"), "{single_field}");
    let english = render_app_for_request(&["ip_session=opaque"]).await;
    assert!(english.contains("Display language: English"), "{english}");
    let unknown = render_app_for_request(&["ip_locale=xx"]).await;
    assert!(unknown.contains("Display language: English"), "{unknown}");
}

#[test]
fn unknown_refusal_code_renders_generic() {
    let unknown = ServerFnError::ServerError {
        message: "not found".into(),
        code: 500,
        details: Some(
            serde_json::from_str(r#"{"schema_version":1,"code":"SomethingNew"}"#).expect("json"),
        ),
    };
    let html = refusal_html(UiLocale::En, &unknown);
    assert!(html.contains("Topic unavailable"), "{html}");
    assert!(html.contains("This request was refused."), "{html}");
    assert!(!html.contains("<button"), "{html}");
    assert!(
        !html.contains("SomethingNew"),
        "no raw text fallback: {html}"
    );
    assert!(!html.contains("not found"), "{html}");
    let html = refusal_html(UiLocale::Ko, &unknown);
    assert!(html.contains("요청이 거절되었습니다."), "{html}");
}

/// The record-claim form with problems, in Korean: every sentence the entry
/// owns is Korean (the choice values stay the server's English tokens), and
/// none of its English catalog values is left.
#[test]
fn the_record_claim_form_with_problems_renders_korean_and_keeps_the_server_tokens() {
    let korean = render(UiLocale::Ko, Screen::ClaimForm);
    for text in [
        "주장 내용",
        "기여 형태",
        "검증 상태",
        "확인 조건",
        "검토 결과",
        "유효 범위",
        "읽을 수 있는 근거",
        "이 주장이 해석하는 고객 진술(선택)",
        "직접 고르세요",
        "주장 내용을 입력하세요",
        "기여 형태를 고르세요",
        "조건부 가정에는 확인 조건이 필요합니다",
        "제출하지 않았습니다: 고칠 항목이 3개 있습니다.",
        "조건부 가정에는 확인 조건이, 검증된 사실에는 검토 결과와 읽을 수 있는 근거가 필요합니다.",
        "고객 진술 1 — 질문 4에 대한 고객 답변 · 1970-01-02에 말함 · 기록자 consultant · 문구 v2 · 진술 3로 대체됨",
        "아직 없음",
        "주장 기록하기</button>",
        "aria-label=\"주장 기록하기\"",
        "<option value=\"Conditional assumption\" selected=true>조건부 가정</option>",
        "<option value=\"Verified fact\">검증된 사실</option>",
        "<option value=\"If premise\">if 전제</option>",
        "<option value=\"Claim\">주장</option>",
    ] {
        assert!(korean.contains(text), "{text}: {korean}");
    }
    // The option values are request tokens, not text: leave them out, and
    // no English catalog value is left on the form.
    let mut text_only = String::new();
    let mut rest = korean.as_str();
    while let Some(at) = rest.find(" value=\"") {
        text_only.push_str(&rest[..at]);
        let after = &rest[at + " value=\"".len()..];
        rest = &after[after.find('"').expect("a closed value") + 1..];
    }
    text_only.push_str(rest);
    assert_eq!(
        english_values_missing_from(&text_only),
        Vec::<String>::new(),
        "{korean}"
    );
    // Positive control: the same form in English does carry them.
    let english = render(UiLocale::En, Screen::ClaimForm);
    assert!(
        !english_values_missing_from(&english).is_empty(),
        "{english}"
    );
    for text in [
        "Claim body is required",
        "Not submitted: 3 fields need attention.",
    ] {
        assert!(english.contains(text), "{text}: {english}");
    }
    // The success presentation itself: the polite status line, in Korean, and
    // no English catalog value on it.
    let recorded = render(UiLocale::Ko, Screen::Recorded);
    assert!(
        recorded.contains("id=\"record-claim-outcome\""),
        "{recorded}"
    );
    assert!(recorded.contains("role=\"status\""), "{recorded}");
    assert!(
        recorded.contains("<span>주장을 기록했습니다.</span>"),
        "{recorded}"
    );
    assert_eq!(
        english_values_missing_from(&recorded),
        Vec::<String>::new(),
        "{recorded}"
    );
    // Positive control: English renders the English sentence on the same line.
    let english_recorded = render(UiLocale::En, Screen::Recorded);
    assert!(
        english_recorded.contains("<span>Claim recorded.</span>"),
        "{english_recorded}"
    );
}

#[test]
fn the_form_status_line_tells_every_outcome_in_korean() {
    use crate::form::FormStatus;
    for (status, text, role) in [
        (
            FormStatus::Unknown,
            "결과를 알 수 없습니다: 결과를 확인하지 못했습니다. 입력은 그대로 두었습니다. 다시 제출하면 같은 요청으로 확인합니다.",
            "alert",
        ),
        (
            FormStatus::UnconfirmedEdited,
            "앞의 제출이 아직 확인되지 않았습니다. 바꾸기 전에 그대로 다시 제출해 확인하세요.",
            "alert",
        ),
        (FormStatus::TopicUnavailable, "사안을 열 수 없음", "alert"),
        (
            FormStatus::Rejected("Withdrawn".into()),
            "기록하지 않았습니다: Withdrawn. 입력은 그대로 두었습니다.",
            "alert",
        ),
    ] {
        let html = render(UiLocale::Ko, Screen::Status(status));
        assert!(html.contains(&format!("<span>{text}</span>")), "{text}: {html}");
        assert!(html.contains(&format!("role=\"{role}\"")), "{html}");
    }
    // No status, no line.
    let mut vdom = VirtualDom::new(|| {
        rsx! { crate::form::FormStatusLine { id: "status".to_string(), status: None } }
    });
    vdom.rebuild_in_place();
    assert_eq!(dioxus_ssr::render(&vdom), "");
}
