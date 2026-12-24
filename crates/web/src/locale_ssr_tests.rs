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
    /// The private AI panel, open, in one of its states.
    Assistant(AssistantCase),
    /// The sharing group of the panel (the member's own shares).
    SharingGroup,
    /// The ready preview of a question, opened in the panel with the
    /// member's other items to add: nothing in the way, or a recipient who
    /// cannot reach an input.
    Preview(bool),
    /// The same preview read again for a change of the topic, after a share
    /// that found the preview changed.
    PreviewUpdating,
    /// The same preview of an insight, a summary, a material and a Q&A, by
    /// the numbered titles the server gives them.
    PreviewTitles,
    /// What others shared with the member.
    Received,
    /// Loaded shares of every kind the server names, received and the
    /// member's own.
    Shares,
    /// The sent-shares list with the placeholder the server delivers for a
    /// material whose deletion was requested, beside ordinary own shares.
    SentShareUnavailable,
    /// The context header of a topic screen.
    Header,
    /// The expert requests, the breadth and depth check, the key question
    /// review and the AI wording suggestions in their states.
    ExpertSurfaces,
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
                state: crate::machine_text::CONDITIONAL_ASSUMPTION.into(),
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
        Screen::Recorded => rsx! {
            crate::form::FormOutcome { base: "record-claim".to_string(), text: Msg::ClaimRecorded }
        },
        Screen::Status(status) => {
            rsx! { crate::form::FormStatusLine { id: "status".to_string(), status: Some(status) } }
        }
        Screen::Assistant(case) => rsx! { AssistantScreen { case } },
        Screen::SharingGroup => rsx! { SharingGroupScreen {} },
        Screen::Preview(blocked) => rsx! { PreviewScreen { blocked } },
        Screen::PreviewUpdating => rsx! { PreviewScreen { blocked: false, updating: true } },
        Screen::PreviewTitles => rsx! { PreviewScreen { blocked: false, titles: true } },
        Screen::Received => rsx! { ReceivedScreen {} },
        Screen::Shares => rsx! { SharesScreen {} },
        Screen::SentShareUnavailable => rsx! { SentShareUnavailableScreen {} },
        Screen::Header => rsx! { HeaderScreen {} },
        Screen::ExpertSurfaces => rsx! { ExpertSurfacesScreen {} },
    }
}

/// The states of the private panel the Korean render is checked in.
#[derive(Clone, Copy, PartialEq)]
enum AssistantCase {
    /// No session opened yet.
    NoSession,
    /// A session with questions left, one turn, an insight and a summary.
    Open,
    /// The question budget spent and the session paused.
    Exhausted,
    /// Every form of the panel with its problems.
    Problems,
    /// A question the server refused with the given code (the AI model
    /// gave no usable answer, the topic changed, or the AI is not available).
    Refused(MessageCodeWire),
    /// A question under way: sent, and waiting for the AI model for 7 seconds.
    Progressing,
}

fn provide_assistance_contexts() {
    use_context_provider(|| crate::live_updates::LiveState {
        notification: Signal::new(None),
        epoch: Signal::new(0),
        applied: Signal::new(None),
    });
    use_context_provider(|| crate::context_header::TopicContext {
        facts: Signal::new(None),
        view: Signal::new(crate::context_header::ContentView::Exploration),
        read_again: Signal::new(0),
        assistant: Signal::new(true),
    });
}

#[component]
fn AssistantScreen(case: AssistantCase) -> Element {
    use crate::assistant_forms::{AskField, InsightField, SummaryField};
    use crate::form::tests::{fixtures, session_read};
    use crate::form::{FormStatus, Issue, Issues};
    provide_assistance_contexts();
    let frame = crate::test_support::provide_frame(&fixtures::topic_data_with_materials(vec![
        fixtures::material(9, "Public evidence", 1),
    ]));
    use_hook(|| {
        let mut session = frame.assistant.session;
        let mut current = session_read();
        let session_id = current.session_id.clone();
        match case {
            AssistantCase::NoSession => {
                session.set(None);
            }
            AssistantCase::Open
            | AssistantCase::Problems
            | AssistantCase::Refused(_)
            | AssistantCase::Progressing => session.set(Some(current)),
            AssistantCase::Exhausted => {
                current.remaining = 0;
                current.exhausted = true;
                session.set(Some(current));
            }
        }
        if let AssistantCase::Refused(code) = case {
            let mut ask = frame
                .assistant
                .forms
                .ask
                .slot(ideapot_kernel::Uuid::nil())
                .model;
            ask.write().draft.question = "What matters?".into();
            ask.write().status = Some(FormStatus::Rejected(crate::test_support::refusal(code)));
        }
        if case == AssistantCase::Progressing {
            use crate::assistant_forms::{AskCtx, AskEdit};
            use crate::form::{ProgressShown, Submission};
            let mut ask = frame
                .assistant
                .forms
                .ask
                .slot(ideapot_kernel::Uuid::nil())
                .model;
            let mut model = ask.write();
            model.pin(&AskCtx {
                session_id,
                objection: None,
            });
            model.edit(AskEdit::Question("What matters?".into()));
            let submission = model.submit(ideapot_kernel::Uuid::from_u128(7));
            assert!(matches!(submission, Submission::Send(_)), "sent");
            let generation = model.generation;
            model.progressed(
                generation,
                ProgressShown {
                    job: ideapot_wire::JobKindWire::PrivateQuestion,
                    stage: ideapot_wire::ProgressStageWire::ModelWait,
                    elapsed_s: 7,
                },
            );
        }
        if case == AssistantCase::Problems {
            let mut ask = frame
                .assistant
                .forms
                .ask
                .slot(ideapot_kernel::Uuid::nil())
                .model;
            ask.write().issues = Issues::new(vec![Issue {
                field: AskField::Question,
                message: Msg::QuestionRequired,
            }]);
            ask.write().status = Some(FormStatus::Invalid(1));
            let insight = frame
                .assistant
                .forms
                .insight
                .slot(ideapot_kernel::Uuid::nil());
            let (mut model, mut on_demand) = (insight.model, insight.on_demand);
            model.write().issues = Issues::new(vec![Issue {
                field: InsightField::Insight,
                message: Msg::InsightRequired,
            }]);
            model.write().status = Some(FormStatus::Invalid(1));
            on_demand.write().open = true;
            let summary = frame
                .assistant
                .forms
                .summary
                .slot(ideapot_kernel::Uuid::nil());
            let (mut model, mut on_demand) = (summary.model, summary.on_demand);
            model.write().issues = Issues::new(vec![Issue {
                field: SummaryField::Turns,
                message: Msg::SummaryTurnsRequired,
            }]);
            model.write().status = Some(FormStatus::Invalid(1));
            on_demand.write().open = true;
        }
    });
    rsx! {
        crate::private_facilitator::PrivateFacilitator {
            topic_id: ideapot_kernel::Uuid::from_u128(7).to_string(),
            topic_title: "Pilot".to_owned(),
        }
    }
}

#[component]
fn SharingGroupScreen() -> Element {
    use crate::form::tests::{fixtures, session_read};
    provide_assistance_contexts();
    let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
    use_hook(|| {
        let mut session = frame.assistant.session;
        session.set(Some(session_read()));
    });
    rsx! {
        crate::sharing_preview::SharingSection { topic_id: ideapot_kernel::Uuid::from_u128(7).to_string() }
    }
}

#[component]
fn PreviewScreen(
    blocked: bool,
    #[props(default)] titles: bool,
    #[props(default)] updating: bool,
) -> Element {
    use crate::form::tests::{fixtures, session_read};
    use ideapot_wire::{
        ShareSelectionWire, SharingBlockWire, SharingContentWire, SharingExcludedWire,
        SharingPreviewRequestWire, SharingPreviewWire, SharingRecipientWire, SharingVersionWire,
    };
    provide_assistance_contexts();
    let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
    let turn = ShareSelectionWire::Turn {
        session_id: ideapot_kernel::Uuid::from_u128(7),
        turn_id: ideapot_kernel::Uuid::from_u128(4),
    };
    let observer = ideapot_kernel::Uuid::from_u128(20);
    use_hook(|| {
        let mut session = frame.assistant.session;
        session.set(Some(session_read()));
        if updating {
            let mut failure = frame.sharing.failure;
            failure.set(Some((
                crate::controls::Tone::Error,
                crate::i18n::Msg::ShareFailChanged,
            )));
        }
        let mut selection = frame.sharing.selection;
        selection.set(vec![turn.clone()]);
        let mut recipients = frame.sharing.recipients;
        recipients.set(vec![observer]);
    });
    let live_read = use_callback(|_: ()| crate::sharing_preview::LiveRead {
        ready: true,
        shown: None,
    });
    let value = SharingPreviewWire {
        content: if titles {
            let content = |kind: &str, title: &str, body: &str| SharingContentWire {
                kind: kind.into(),
                title: title.into(),
                author: "tracer_owner".into(),
                body: body.into(),
                question: None,
                answer: None,
                inputs: Vec::new(),
                stale: Vec::new(),
                material_metadata: None,
            };
            vec![
                content("Insight", "Insight 1", "본문 하나"),
                content("AI summary", "AI summary 2", "본문 둘"),
                // A material whose own title reads like an insight's.
                content("Material", "Insight 1", "본문 셋"),
                content("Q&A", "Q&A 3", "본문 넷"),
            ]
        } else {
            vec![SharingContentWire {
                kind: crate::machine_text::SHARING_KIND_QA.into(),
                title: "Q&A 1".into(),
                author: "tracer_owner".into(),
                body: String::new(),
                question: Some("What matters?".into()),
                answer: None,
                inputs: Vec::new(),
                stale: Vec::new(),
                material_metadata: None,
            }]
        },
        candidates: vec![SharingRecipientWire {
            principal_id: observer,
            handle: "tracer_observer".into(),
        }],
        recipients: Vec::new(),
        excluded: SharingExcludedWire {
            turns: 0,
            insights: 1,
            summaries: 0,
        },
        blocks: if blocked {
            vec![SharingBlockWire {
                recipient_id: observer,
                recipient_handle: "tracer_observer".into(),
                input_title: "Notes".into(),
                item_title: "AI summary 1".into(),
            }]
        } else {
            Vec::new()
        },
        expected_versions: vec![SharingVersionWire { token: "v1".into() }],
    };
    rsx! {
        crate::sharing_preview::PreviewReady {
            topic: ideapot_kernel::Uuid::from_u128(1),
            place: crate::sharing_preview::PreviewPlace::Panel,
            opened: turn.clone(),
            request: SharingPreviewRequestWire {
                topic_id: ideapot_kernel::Uuid::from_u128(1),
                items: vec![turn.clone()],
                recipients: vec![observer],
            },
            value,
            loaded: !updating,
            live_read,
            onfollow: |_: String| {},
        }
    }
}

#[component]
fn ReceivedScreen() -> Element {
    provide_assistance_contexts();
    rsx! {
        crate::sharing_preview::ReceivedShares {
            topic_id: ideapot_kernel::Uuid::from_u128(7),
            workbench_revision: Signal::new(0),
            onfollow: |_: String| {},
        }
    }
}

#[component]
fn SharesScreen() -> Element {
    use ideapot_wire::{OwnShareWire, SharedItemWire, SharingContentWire, SharingRecipientWire};
    let t = crate::i18n::use_text();
    let content = |kind: &str, title: &str, body: &str| SharingContentWire {
        kind: kind.into(),
        title: title.into(),
        author: "tracer_owner".into(),
        body: body.into(),
        question: None,
        answer: None,
        inputs: Vec::new(),
        material_metadata: None,
        stale: Vec::new(),
    };
    let received = [
        content("Insight", "Insight", "The cost owner is open"),
        content("AI summary", "AI summary", "A summary"),
        // A material whose own title happens to be a kind's word.
        content("Material", "Insight", "Meeting notes"),
    ];
    let own = [
        content("Insight", "Insight", "비용 담당자가 비어 있음"),
        content("AI summary", "AI summary", "요약 본문"),
        content("Material", "회의 메모", ""),
        content("Insight", "Insight", "The cost owner is open"),
    ];
    let own = own.map(|content| OwnShareWire {
        share_id: ideapot_kernel::Uuid::from_u128(9),
        content,
        recipients: vec![SharingRecipientWire {
            principal_id: ideapot_kernel::Uuid::from_u128(3),
            handle: "observer".into(),
        }],
        unavailable: None,
    });
    rsx! {
        for (index, content) in received.into_iter().enumerate() {
            crate::sharing_preview::ReceivedShareItem {
                key: "{index}",
                share: SharedItemWire {
                    share_id: ideapot_kernel::Uuid::from_u128(index as u128 + 1),
                    sharer: "tracer_owner".into(),
                    content,
                },
                onfollow: |_: String| {},
            }
        }
        for (index, share) in own.iter().enumerate() {
            p { key: "{index}", "{crate::sharing_preview::own_share_line(t, share)}" }
        }
    }
}

#[component]
fn SentShareUnavailableScreen() -> Element {
    use ideapot_wire::{OwnShareWire, SharingContentWire, SharingRecipientWire};
    let t = crate::i18n::use_text();
    let content = |kind: &str, title: &str, body: &str| SharingContentWire {
        kind: kind.into(),
        title: title.into(),
        author: "tracer_owner".into(),
        body: body.into(),
        question: None,
        answer: None,
        inputs: Vec::new(),
        material_metadata: None,
        stale: Vec::new(),
    };
    let own = [
        // Exactly what the server delivers for a text-blocked material: an
        // empty material and the closed unavailable state.
        (
            content("Material", "", ""),
            Some(ideapot_wire::OwnShareUnavailableWire::MaterialText),
        ),
        // Ordinary own shares of an insight, in each language's words.
        (
            content("Insight", "Insight", "비용 담당자가 비어 있음"),
            None,
        ),
        (
            content("Insight", "Insight", "The cost owner is open"),
            None,
        ),
    ];
    let own = own.map(|(content, unavailable)| OwnShareWire {
        share_id: ideapot_kernel::Uuid::from_u128(9),
        content,
        recipients: vec![SharingRecipientWire {
            principal_id: ideapot_kernel::Uuid::from_u128(3),
            handle: "observer".into(),
        }],
        unavailable,
    });
    rsx! {
        for (index, share) in own.iter().enumerate() {
            p { key: "{index}", "{crate::sharing_preview::own_share_line(t, share)}" }
        }
    }
}

#[component]
fn HeaderScreen() -> Element {
    use crate::context_header::{ContentView, ContextHeader, Freshness, HeaderFacts, TopicContext};
    use_context_provider(|| TopicContext {
        facts: Signal::new(Some(HeaderFacts {
            topic_id: "t1".into(),
            purpose: "Ship".into(),
            purpose_version: 1,
            topic_version: 1,
            purpose_change: None,
            freshness: Freshness::Current,
        })),
        view: Signal::new(ContentView::Exploration),
        read_again: Signal::new(0),
        assistant: Signal::new(false),
    });
    rsx! {
        ContextHeader {
            area: Msg::AreaEvidence,
            title: "Pilot".to_owned(),
            topic_id: "t1".to_owned(),
            area_kind: crate::workspace_nav::Area::Evidence,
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

/// Scan rendered text and its text alternatives, not protocol attributes
/// such as `aria-current` or `autocomplete="current-password"`.
fn catalog_surface(html: &str) -> String {
    let mut surface = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        surface.push_str(&rest[..start]);
        let tag_start = &rest[start..];
        let mut quote = None;
        let end = tag_start
            .char_indices()
            .find_map(|(at, ch)| {
                match (quote, ch) {
                    (Some(open), close) if open == close => quote = None,
                    (None, '\'' | '"') => quote = Some(ch),
                    (None, '>') => return Some(at),
                    _ => {}
                }
                None
            })
            .expect("a closed SSR tag");
        let tag = &tag_start[..end];
        for name in [
            "aria-label",
            "aria-description",
            "title",
            "alt",
            "placeholder",
            "label",
        ] {
            for quote in ['\'', '"'] {
                let marker = format!(" {name}={quote}");
                if let Some((_, after)) = tag.split_once(&marker) {
                    let value = after.split(quote).next().expect("an attribute value");
                    surface.push('\n');
                    surface.push_str(value);
                }
            }
        }
        rest = &tag_start[end + 1..];
    }
    surface.push_str(rest);
    surface
}

/// English catalog values absent from Korean text, except values intentionally
/// shared by both catalogs (including the product and target-language names).
fn english_values_missing_from(korean_screen: &str) -> Vec<String> {
    let english = Text::new(UiLocale::En);
    let korean = Text::new(UiLocale::Ko);
    let surface = catalog_surface(korean_screen);
    Msg::EXAMPLES
        .iter()
        .filter(|msg| !matches!(msg, Msg::ProductName | Msg::LocaleSwitchAction))
        .map(|msg| english.get(msg.clone()).into_owned())
        .filter(|value| value.chars().count() >= 3)
        .filter(|value| surface.contains(value.as_str()))
        // A value both catalogs share (arguments only) is not English text.
        .filter(|value| {
            !Msg::EXAMPLES
                .iter()
                .any(|msg| korean.get(msg.clone()).as_ref() == value.as_str())
        })
        .collect()
}

#[test]
fn the_catalog_scan_keeps_visible_text_and_text_alternatives_not_protocol_attributes() {
    let protocol =
        r#"<p aria-current="page" autocomplete="current-password" data-state="current">현재</p>"#;
    assert!(english_values_missing_from(protocol).is_empty());
    assert!(english_values_missing_from("<p>current</p>")
        .iter()
        .any(|value| value == "current"));
    for name in [
        "aria-label",
        "aria-description",
        "title",
        "alt",
        "placeholder",
        "label",
    ] {
        let html = format!("<span {name}=\"current\">현재</span>");
        assert!(
            english_values_missing_from(&html)
                .iter()
                .any(|value| value == "current"),
            "{name}: {html}"
        );
    }
    assert!(
        english_values_missing_from("<span title='x > current'>현재</span>")
            .iter()
            .any(|value| value == "current")
    );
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
    // missing principal. Their payloads are the same code; so is the screen.
    use crate::routes::{topic_read_failure, topic_refused};
    use ideapot_application::PortError;
    let denied = topic_read_failure(PortError::Denied);
    let missing = topic_read_failure(PortError::NotFound);
    let malformed = topic_refused();
    let unauthenticated = topic_refused();
    for error in [&denied, &missing, &malformed, &unauthenticated] {
        assert!(topic_read_refusal(error).is_some(), "{error}");
    }
    assert_eq!(denied.to_string(), missing.to_string());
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
    // The open-topic outcome: the catalog words the refusal's code.
    assert_eq!(
        visible_text(&render(
            ko,
            Screen::Outcome(Some(crate::home::OpenOutcome::Rejected(
                crate::test_support::refusal(MessageCodeWire::Denied)
            )))
        )),
        "사안을 열지 못했습니다: 이 요청은 허용되지 않습니다."
    );
    assert_eq!(
        visible_text(&render(
            ko,
            Screen::Outcome(Some(crate::home::OpenOutcome::Unknown))
        )),
        "사안이 열렸는지 확인하지 못했습니다. 다시 사안 열기를 누르면 같은 요청을 보내므로 두 번 열리지 않습니다."
    );
    // Refusal, generic refusal and a transient failure.
    let refused = topic_read_refusal(&refused(MessageCodeWire::TopicUnavailable));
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
    // Protocol option values are not user-facing text; their labels above are.
    assert_eq!(
        english_values_missing_from(&korean),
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
            FormStatus::Rejected(crate::test_support::refusal(MessageCodeWire::Denied)),
            "기록하지 않았습니다: 이 요청은 허용되지 않습니다. 입력은 그대로 두었습니다.",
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

/// The authoring forms of S-02 the Korean render is checked on.
#[derive(Clone, Copy, PartialEq)]
enum Authoring {
    Review,
    Raise,
    Maintain,
    Resolve,
    Purpose,
    Propose,
    ReviseInvariant,
    Relate,
    /// Every form's opening button and success sentence.
    Disclosures,
}

#[component]
fn AuthoringHarness(locale: UiLocale, kind: Authoring) -> Element {
    use_context_provider(|| locale);
    authoring_screen(kind)
}

fn authoring_screen(kind: Authoring) -> Element {
    use crate::form::tests::fixtures;
    use crate::form::{FormStatus, Issue, Issues};
    use crate::objection_forms::{
        MaintainDraft, MaintainField, MaintainObjectionFormView, RaiseDraft, RaiseField,
        RaiseObjectionFormView, ResolveDraft, ResolveField, ResolveObjectionFormView,
    };
    use crate::relation_form::{RelateClaimsFormView, RelateDraft, RelateField};
    use crate::review_form::{ReviewClaimFormView, ReviewDraft, ReviewField};
    use crate::topic_forms::{
        InvariantDraft, InvariantField, InvariantFormView, PurposeDraft, PurposeField,
        PurposeFormView,
    };
    let invalid = |count| Some(FormStatus::Invalid(count));
    match kind {
        Authoring::Review => rsx! {
            ReviewClaimFormView {
                base: "review-claim-1".to_owned(),
                draft: ReviewDraft {
                    state: crate::machine_text::CONDITIONAL_ASSUMPTION.into(),
                    ..ReviewDraft::default()
                },
                issues: Issues::new(vec![
                    Issue { field: ReviewField::Result, message: Msg::ReviewResultRequired },
                    Issue { field: ReviewField::Evidence, message: Msg::ClaimEvidenceRequired },
                ]),
                status: invalid(2),
                busy: false,
                materials: vec![fixtures::material(1, "Memo", 2)],
                statements: vec![fixtures::statement(1, Some(4))],
            }
        },
        Authoring::Raise => rsx! {
            RaiseObjectionFormView {
                base: "raise-objection-1".to_owned(),
                draft: RaiseDraft { version: 2, ..RaiseDraft::default() },
                issues: Issues::new(vec![Issue {
                    field: RaiseField::Reason,
                    message: Msg::ObjectionReasonRequired,
                }]),
                status: invalid(1),
                busy: false,
                claim_body: "A disputed claim".to_owned(),
                citations: vec![("x:1".to_owned(), "Memo v1".to_owned())],
            }
        },
        Authoring::Maintain => rsx! {
            MaintainObjectionFormView {
                base: "maintain-objection-2".to_owned(),
                draft: MaintainDraft::default(),
                issues: Issues::<MaintainField>::none(),
                status: None,
                busy: false,
            }
        },
        Authoring::Resolve => rsx! {
            ResolveObjectionFormView {
                base: "resolve-objection-2".to_owned(),
                draft: ResolveDraft {
                    resolution: crate::machine_text::RESOLUTION_ACCEPTED.into(),
                    ..ResolveDraft::default()
                },
                issues: Issues::new(vec![
                    Issue { field: ResolveField::State, message: Msg::ClaimStateRequired },
                    Issue { field: ResolveField::Result, message: Msg::ReviewResultRequired },
                    Issue { field: ResolveField::Evidence, message: Msg::AcceptanceEvidenceRequired },
                ]),
                status: invalid(3),
                busy: false,
                materials: vec![fixtures::material(1, "Memo", 2)],
            }
        },
        Authoring::Purpose => rsx! {
            PurposeFormView {
                base: "revise-purpose".to_owned(),
                draft: PurposeDraft::default(),
                issues: Issues::new(vec![
                    Issue { field: PurposeField::Purpose, message: Msg::PurposeRequired },
                    Issue { field: PurposeField::Reason, message: Msg::ChangeReasonRequired },
                ]),
                status: invalid(2),
                busy: false,
            }
        },
        Authoring::Propose | Authoring::ReviseInvariant => rsx! {
            InvariantFormView {
                base: "propose-invariant".to_owned(),
                revision: kind == Authoring::ReviseInvariant,
                draft: InvariantDraft::default(),
                issues: Issues::new(vec![
                    Issue { field: InvariantField::Statement, message: Msg::InvariantStatementRequired },
                    Issue { field: InvariantField::Source, message: Msg::InvariantSourceRequired },
                    Issue { field: InvariantField::Applicability, message: Msg::InvariantApplicabilityRequired },
                ]),
                status: invalid(3),
                busy: false,
            }
        },
        Authoring::Relate => rsx! {
            RelateClaimsFormView {
                base: "relate-claims".to_owned(),
                draft: RelateDraft::default(),
                issues: Issues::new(vec![
                    Issue { field: RelateField::From, message: Msg::ClaimChoiceRequired },
                    Issue { field: RelateField::Kind, message: Msg::RelationKindRequired },
                    Issue { field: RelateField::To, message: Msg::SelfRelation },
                ]),
                status: invalid(3),
                busy: false,
                claims: vec![("1".to_owned(), "A claim".to_owned())],
            }
        },
        Authoring::Disclosures => {
            let pairs = [
                (Msg::ReviewClaimOpen, Msg::OutcomeClaimReviewed),
                (Msg::RaiseObjectionOpen, Msg::OutcomeObjectionRaised),
                (Msg::MaintainObjectionOpen, Msg::OutcomePositionMaintained),
                (Msg::ResolveObjectionOpen, Msg::OutcomeResolutionRecorded),
                (Msg::RevisePurposeOpen, Msg::OutcomePurposeRevised),
                (Msg::ProposeInvariantOpen, Msg::OutcomeInvariantProposed),
                (Msg::ReviseInvariantOpen, Msg::OutcomeInvariantRevised),
                (Msg::RelateClaimsOpen, Msg::OutcomeRelationRecorded),
            ];
            rsx! {
                for (index, (label, outcome)) in pairs.into_iter().enumerate() {
                    Opener { key: "{index}", index, label, outcome }
                }
            }
        }
    }
}

/// One opening button with its recorded sentence, as a form draws them.
#[component]
fn Opener(index: usize, label: Msg, outcome: Msg) -> Element {
    let on_demand = use_signal(|| crate::form::OnDemand {
        open: false,
        recorded: true,
        focus_pending: None,
        ..crate::form::OnDemand::default()
    });
    rsx! {
        crate::form::FormToggle {
            base: format!("form-{index}"),
            label,
            outcome,
            on_demand,
            offered: true,
        }
    }
}

fn render_authoring(locale: UiLocale, kind: Authoring) -> String {
    let mut vdom =
        VirtualDom::new_with_props(AuthoringHarness, AuthoringHarnessProps { locale, kind });
    vdom.rebuild_in_place();
    dioxus_ssr::render(&vdom)
}

/// The render without its request tokens (the `value` attributes).
fn without_values(html: &str) -> String {
    let mut text_only = String::new();
    let mut rest = html;
    while let Some(at) = rest.find(" value=\"") {
        text_only.push_str(&rest[..at]);
        let after = &rest[at + " value=\"".len()..];
        rest = &after[after.find('"').expect("a closed value") + 1..];
    }
    text_only.push_str(rest);
    text_only
}

/// The S-02 authoring forms with problems, in Korean: every sentence the entry
/// owns is Korean (the choice values stay the server's English tokens), and
/// none of its English catalog values is left.
#[test]
fn the_s02_authoring_forms_with_problems_render_korean_and_keep_the_server_tokens() {
    for (kind, texts) in [
        (
            Authoring::Review,
            vec![
                "aria-label=\"주장 검토\"",
                "기여는 사안 구성원 모두에게 보입니다.",
                "검증 상태",
                "확인 조건",
                "검토 결과를 입력하세요",
                "검증된 사실에는 읽을 수 있는 근거가 필요합니다",
                "지금 읽을 수 있는 인용이 선택된 채 시작합니다. 선택을 풀면 그 인용이 빠집니다.",
                "지금 인용이 선택된 채 시작합니다. 선택을 풀면 인용이 빠지고 고객 진술 자체는 바뀌지 않습니다.",
                "제출하지 않았습니다: 고칠 항목이 2개 있습니다.",
                "주장 검토</button>",
                "<option value=\"Verified fact\">검증된 사실</option>",
            ],
        ),
        (
            Authoring::Raise,
            vec![
                "aria-label=\"반론 제기\"",
                "공개 대상: 사안 구성원. 반론과 이유는 대상 근거가 비공개여도 사안 구성원 모두에게 보입니다.",
                "대상 주장: A disputed claim · 버전 2",
                "반론 대상 근거",
                "<option value=\"claim-only\">주장만(인용 대상 없음)</option>",
                "반론 이유를 입력하세요",
                "제출하지 않았습니다: 고칠 항목이 1개 있습니다.",
                "반론 제기</button>",
            ],
        ),
        (
            Authoring::Maintain,
            vec![
                "aria-label=\"반론 유지\"",
                "공개 대상: 사안 구성원. 팀 합의가 아니라 명시한 행동을 기록합니다.",
                "알려진 이유는 선택입니다. 모르는 동기는 추정하지 않습니다.",
                "알려진 이유",
                "반론 유지</button>",
            ],
        ),
        (
            Authoring::Resolve,
            vec![
                "aria-label=\"반론 해결\"",
                "<option value=\"Accepted\" selected=true>수용</option>",
                "<option value=\"Unresolved\">미해결</option>",
                "<option value=\"Rejected\">거절</option>",
                "수용하려면 사안 구성원 모두가 볼 수 있는 근거와 검토 결과가 필요합니다. 주장 내용이 아니라 검토 상태를 바로잡습니다.",
                "검증 상태를 고르세요",
                "반론을 수용하려면 읽을 수 있는 근거가 필요합니다",
                "제출하지 않았습니다: 고칠 항목이 3개 있습니다.",
                "반론 해결</button>",
            ],
        ),
        (
            Authoring::Purpose,
            vec![
                "aria-label=\"목적 수정\"",
                "목적을 입력하세요",
                "변경 이유를 입력하세요",
                "제출하지 않았습니다: 고칠 항목이 2개 있습니다.",
                "목적 수정</button>",
            ],
        ),
        (
            Authoring::Propose,
            vec![
                "aria-label=\"불변 조건 제안\"",
                "불변 조건 진술을 입력하세요",
                "불변 조건 출처를 입력하세요",
                "불변 조건 적용 범위를 입력하세요",
                "불변 조건 제안</button>",
            ],
        ),
        (
            Authoring::ReviseInvariant,
            vec![
                "aria-label=\"불변 조건 수정\"",
                "변경 이유",
                "불변 조건 수정</button>",
            ],
        ),
        (
            Authoring::Relate,
            vec![
                "aria-label=\"주장 관계 기록\"",
                "기준 주장",
                "관계 종류",
                "대상 주장",
                "<option value=\"Depends on\">의존</option>",
                "<option value=\"Disputes\">반박</option>",
                "주장을 고르세요.",
                "관계 종류를 고르세요",
                "주장은 자기 자신과 관계 지을 수 없습니다",
                "방향: 기준 주장이 대상 주장에 의존하거나 반박합니다. 모든 반박은 미해결로 남습니다.",
                "주장 관계 기록</button>",
            ],
        ),
        (
            Authoring::Disclosures,
            vec![
                "이 주장 검토하기</button>",
                "반론 제기하기</button>",
                "이 반론 유지하기</button>",
                "이 반론 해결하기</button>",
                "목적 수정하기</button>",
                "불변 조건 제안하기</button>",
                "이 불변 조건 수정하기</button>",
                "두 주장 관계 짓기</button>",
                "<span>검토를 기록했습니다.</span>",
                "<span>반론을 제기했습니다.</span>",
                "<span>입장을 기록했습니다.</span>",
                "<span>해결을 기록했습니다.</span>",
                "<span>목적을 수정했습니다.</span>",
                "<span>불변 조건을 제안했습니다.</span>",
                "<span>불변 조건을 수정했습니다.</span>",
                "<span>관계를 기록했습니다.</span>",
            ],
        ),
    ] {
        let korean = render_authoring(UiLocale::Ko, kind);
        for text in texts {
            assert!(korean.contains(text), "{text}: {korean}");
        }
        // No English catalog value is left on the form: the request tokens
        // (the option values) are not text.
        assert_eq!(
            english_values_missing_from(&without_values(&korean)),
            Vec::<String>::new(),
            "{korean}"
        );
        // Positive control: the same form in English does carry them.
        let english = render_authoring(UiLocale::En, kind);
        assert!(
            !english_values_missing_from(&english).is_empty(),
            "{english}"
        );
    }
    // The English sentences the entry keeps: the server's own words and the
    // old sentence where nothing changed.
    let english = render_authoring(UiLocale::En, Authoring::Relate);
    for text in [
        "Choose a claim.",
        "Choose a relation kind",
        "a claim cannot relate to itself",
        "Not submitted: 3 fields need attention.",
    ] {
        assert!(english.contains(text), "{text}: {english}");
    }
}

/// The material forms with problems, in Korean: everything the entry owns is
/// the catalog's (the choice values and the server's sentences stay as the
/// server says them), and none of its English values is left; the English
/// render is the positive control.
#[test]
fn the_material_forms_with_problems_render_korean_and_keep_the_server_tokens() {
    use crate::form::{FormStatus, Issue};
    use crate::material_forms::tests::{
        render_register_in, render_source_change_in, render_version_in,
    };
    use crate::material_forms::{
        InputKind, OfflineKind, RegisterDraft, RegisterField, SourceChangeField, VersionField,
    };
    use crate::materials::OriginalKind;
    fn invalid<F>(field: F, message: Msg) -> Issue<F> {
        Issue { field, message }
    }
    let register = |locale| {
        render_register_in(
            RegisterDraft::default(),
            vec![
                invalid(RegisterField::Title, Msg::MaterialTitleRequired),
                invalid(RegisterField::File, Msg::ChooseRegistrationFile),
                invalid(RegisterField::Audience, Msg::AudienceRequired),
            ],
            Some(FormStatus::Invalid(3)),
            locale,
        )
    };
    let korean = register(UiLocale::Ko);
    for text in [
        "aria-label=\"자료 등록\"",
        "기여는 사안 구성원 모두에게 보입니다. 자료의 공개 범위는 직접 고른 공개 대상을 따릅니다.",
        "자료 입력",
        "파일</label>",
        "오프라인 기록</label>",
        "온라인 자료</label>",
        "자료 제목",
        "자료 파일",
        "자료 제목을 입력하세요",
        "비어 있지 않은 UTF-8 .md 파일, .pdf나 .docx 파일 또는 .png, .jpg, .webp 이미지를 고르세요.",
        "이 자료를 열 수 있는 사람을 고르세요",
        "제출하지 않았습니다: 고칠 항목이 3개 있습니다.",
        "마크다운 원본 미리보기",
        "<option value=\"Topic members\">사안 구성원</option>",
        "<option value=\"Only me\">나만</option>",
        "접근과 효과",
        "<dt>기본값</dt>",
        "<dt>내 선택</dt>",
        "기본값은 새 자료에만 적용되고 이전 자료를 공개하지 않습니다.",
        "원본 위치",
        "원본 버전",
        "작성일(UTC 날짜)",
        "자료 등록</button>",
    ] {
        assert!(korean.contains(text), "{text}: {korean}");
    }
    let english = register(UiLocale::En);
    for msg in [
        Msg::RegisterMaterialFormName,
        Msg::MaterialAudienceNote,
        Msg::MaterialInputLegend,
        Msg::MaterialTitleLabel,
        Msg::MaterialFileLabel,
        Msg::MaterialTitleRequired,
        Msg::ChooseRegistrationFile,
        Msg::AudienceRequired,
        Msg::MarkdownPreviewHeading,
        Msg::PermissionHeading,
        Msg::PermissionDefault,
        Msg::PermissionChoice,
        Msg::PermissionDefaultNote,
        Msg::OriginalLocationLabel,
        Msg::OriginalVersionLabel,
        Msg::AuthoredOnLabel,
        Msg::DefaultLoading,
    ] {
        let value = Text::new(UiLocale::En).get(msg.clone());
        assert!(english.contains(value.as_ref()), "English control: {msg:?}");
        assert!(
            !korean.contains(value.as_ref()),
            "English left: {msg:?}: {korean}"
        );
    }

    // The offline branch and the image fields.
    let offline = render_register_in(
        RegisterDraft {
            input: InputKind::Offline,
            offline_kind: Some(OfflineKind::Record),
            ..RegisterDraft::default()
        },
        vec![
            invalid(RegisterField::OfflineKind, Msg::OfflineKindRequired),
            invalid(RegisterField::Context, Msg::ContextRequired),
            invalid(RegisterField::Quote, Msg::QuoteRequired),
        ],
        Some(FormStatus::Invalid(3)),
        UiLocale::Ko,
    );
    for text in [
        "오프라인 기록 종류",
        "참여 맥락",
        "직접 인용",
        "기록자 해석",
        "<option value=\"Record\" selected=true>직접 기록</option>",
        "<option value=\"Explanation\">기록자 설명</option>",
        "<option value=\"Missing\">기록 없음</option>",
        "오프라인 기록의 종류를 고르세요",
        "누가 어떤 역할로 참여했는지 입력하세요",
        "기록의 직접 인용을 입력하세요",
        "오프라인 기록은 내가 가진 회의 기록이나 종이 기록을 글로 입력한 것입니다.",
        "직접 인용은 기록 자체의 말입니다.",
    ] {
        assert!(offline.contains(text), "{text}: {offline}");
    }
    for english in [
        "Offline record kind",
        "Participation context",
        "Direct record",
        "Recorder explanation",
        "An offline record is a meeting",
        "Enter the direct quote of the record",
    ] {
        assert!(
            !offline.contains(english),
            "English left: {english}: {offline}"
        );
    }

    // A new version of an image, a withdrawal and a report.
    let version = render_version_in(
        Some(OriginalKind::Image),
        vec![
            invalid(VersionField::File, Msg::ChooseImage),
            invalid(VersionField::Interpretation, Msg::InterpretationRequired),
            invalid(VersionField::Position, Msg::InterpretationRequired),
            invalid(VersionField::Reason, Msg::VersionReasonRequired),
        ],
        Some(FormStatus::Invalid(4)),
        UiLocale::Ko,
    );
    for text in [
        "aria-label=\"새 버전 등록\"",
        "자료 파일",
        ".png, .jpg, .webp 파일을 고르세요.",
        "해석과 이미지 안 위치를 입력하세요",
        "새 버전의 이유를 입력하세요",
        "이미지 안 위치",
        "다시 읽기",
        "제출하지 않았습니다: 고칠 항목이 4개 있습니다.",
        "새 버전 등록</button>",
    ] {
        assert!(version.contains(text), "{text}: {version}");
    }
    for english in [
        "Register new version",
        "Reason for new version",
        "Position in image",
        "Read again",
    ] {
        assert!(
            !version.contains(english),
            "English left: {english}: {version}"
        );
    }
    let withdrawal = render_source_change_in(
        true,
        vec![invalid(
            SourceChangeField::Reason,
            Msg::MaterialReasonRequired,
        )],
        Some(FormStatus::Invalid(1)),
        UiLocale::Ko,
    );
    for text in [
        "aria-label=\"자료 철회\"",
        "이유를 입력하세요",
        "제출하지 않았습니다: 고칠 항목이 1개 있습니다.",
        "자료 철회</button>",
    ] {
        assert!(withdrawal.contains(text), "{text}: {withdrawal}");
    }
    let report = render_source_change_in(false, vec![], None, UiLocale::Ko);
    assert!(
        report.contains("aria-label=\"원본 위치 접근 불가 보고\""),
        "{report}"
    );
    assert!(
        report.contains("원본 위치 접근 불가 보고</button>"),
        "{report}"
    );
    for english in ["Report original location unavailable", "Withdraw material"] {
        assert!(
            !report.contains(english) && !withdrawal.contains(english),
            "{english}"
        );
    }
}

/// The materials section, a source-record and its permission-panel in Korean:
/// labels, state names, lines, the panel, the opening buttons; the
/// titles, the server's tokens and sentences stay as they are.
#[test]
fn the_materials_section_renders_korean_and_the_english_render_is_the_control() {
    use crate::form::tests::fixtures;
    use ideapot_wire::workbench::ChangeReasonWire;
    let mut withdrawn = fixtures::material(1, "Brief", 2);
    withdrawn.withdrawal = Some(ChangeReasonWire {
        reason: "Wrong file".into(),
        changed_by: "owner".into(),
        changed_at_micros: 0,
    });
    withdrawn.excluded = true;
    withdrawn.can_share = true;
    withdrawn.can_revise = true;
    withdrawn.can_withdraw = true;
    withdrawn.can_report_access_lost = true;
    let mut pdf = fixtures::material(2, "Memo", 1);
    pdf.channel = "PDF".into();
    pdf.has_original = true;
    pdf.extraction = Some("Extraction unconfirmed".into());
    pdf.unconfirmed = true;
    pdf.excluded = true;
    pdf.audience = "Only me".into();
    // Cited as evidence and offered to a summary: the AI sentence (342).
    let plan = fixtures::material(3, "Plan", 1);
    let mut data = fixtures::topic_data(vec![]);
    data.materials = vec![withdrawn, pdf, plan];
    data.inaccessible_evidence_count = 1;
    let korean = crate::materials::tests::render_in(data.clone(), UiLocale::Ko, true);
    for text in [
        "자료",
        "자료 등록하기</button>",
        "인용 근거 1개에 접근할 수 없습니다. 독립 검토의 한계이며 반박이 아닙니다.",
        "owner · 버전 2 ·",
        "· 사안 구성원</p>",
        "형식: 마크다운",
        "상태:",
        "철회됨",
        "확인되지 않음",
        "원본과 추출",
        "<h4 class=\"type-label\">원본</h4>",
        "원본 열기",
        "<h4 class=\"type-label\">추출</h4>",
        "원본 위치: ",
        "작성일: 알 수 없음",
        "이 자료를 인용한 주장",
        "접근과 효과",
        "<dt>열 수 있는 사람</dt>",
        "<dt>근거와 AI 맥락</dt>",
        "사안 구성원 모두가 열 수 있습니다.",
        "나와, 내가 명시적으로 공유한 사람만 열 수 있습니다.",
        "근거나 AI 맥락으로 쓰이지 않습니다.",
        "근거로 인용할 수 있고, 비공개 AI 요약을 만들 때 입력으로 고를 수 있습니다.",
        "공유하기 전에 받는 사람과 권한을 먼저 보여 줍니다.",
        "자료 열기</button>",
        "버전 이력",
        "새 버전 등록하기</button>",
        "이 자료 철회하기</button>",
        "원본 위치 접근 불가 알리기</button>",
        "공유</button>",
        "철회한 사람",
    ] {
        // A few of these are fragments of one catalog sentence; each must be
        // somewhere in the render.
        let found =
            korean.contains(text) || (text == "철회한 사람" && korean.contains("owner이(가) "));
        assert!(found, "{text}: {korean}");
    }
    let english = crate::materials::tests::render_in(data, UiLocale::En, true);
    for msg in [
        Msg::StateLabel,
        Msg::StateWithdrawn,
        Msg::StateUnconfirmed,
        Msg::OriginalAndExtractionGroup,
        Msg::OriginalHeading,
        Msg::OpenOriginalLink,
        Msg::LinkedClaimsHeading,
        Msg::PermissionHeading,
        Msg::PermissionWho,
        Msg::PermissionEffect,
        Msg::PermissionTopicMembers,
        Msg::PermissionOnlyMe,
        Msg::PermissionExcluded,
        Msg::PermissionEvidenceAndAi,
        Msg::PermissionShareNote,
        Msg::OpenMaterialAction,
        Msg::VersionHistoryHeading,
        Msg::RegisterMaterialOpen,
        Msg::RegisterVersionOpen,
        Msg::WithdrawMaterialOpen,
        Msg::ReportLocationOpen,
    ] {
        let value = Text::new(UiLocale::En).get(msg.clone());
        assert!(
            english.contains(value.as_ref()),
            "English control: {msg:?}: {english}"
        );
        assert!(
            !korean.contains(value.as_ref()),
            "English left: {msg:?}: {korean}"
        );
    }
    // The heading is the catalog's; the server's own token that says
    // "Extraction unconfirmed" is as the server said it.
    assert!(
        english.contains("<h4 class=\"type-label\">Extraction</h4>"),
        "{english}"
    );
    assert!(
        !korean.contains("<h4 class=\"type-label\">Extraction</h4>"),
        "{korean}"
    );
    // The server's own words and the member's own are as they came.
    assert!(korean.contains(": Wrong file"), "{korean}");
    assert!(
        korean.contains("Brief") && korean.contains("Memo"),
        "{korean}"
    );
    assert!(korean.contains("Extraction unconfirmed"), "{korean}");
}

/// The sentences of the private panel and the sharing preview, in Korean:
/// every sentence the entry owns is Korean, and none of its English catalog
/// values is left (the 22 slots of the panel keep their older markup).
#[test]
fn the_private_panel_renders_korean_in_every_state() {
    // No session yet.
    let none = render(UiLocale::Ko, Screen::Assistant(AssistantCase::NoSession));
    for text in [
        "개인 질문 · AI 퍼실리테이터",
        "개인 질문 닫기",
        "비공개 — 공유를 고르기 전까지 다른 구성원은 보지 않습니다.",
        "이 대화는 나만 봅니다. AI 응답은 동의나 공유된 결정이 아닙니다.",
        "이 사안의 비공개 AI 세션이 아직 열리지 않았습니다.",
        "비공개 세션 열기",
        "AI에게 비공개로 묻기",
        "퍼실리테이션 목적",
        "고급: 퍼실리테이션 목적",
        "일반(목적 지정 없음)",
        "선택 사항입니다. 일반(목적 지정 없음)은 보통의 답을 주고, 명료화·상충 확인·관점 수집·통찰 생성·소크라테스 질문을 고르면 AI가 그 방식으로 답합니다.",
        "명료화",
        "상충 확인",
        "관점 수집",
        "통찰 생성",
        "소크라테스 질문",
        "공유해야만 다른 구성원이 볼 수 있습니다.",
        "질문하면 내 질문과 여기서 볼 수 있는 주장·조건·이의가 이 사안의 데이터 처리 승인에 따라 OpenAI로 전송됩니다.",
        "다른 비공개 도구",
        "비공개로 질문하기",
        "내 공유",
        "공유",
    ] {
        assert!(none.contains(text), "{text}: {none}");
    }
    // A session with its turn, insight and summary.
    let open = render(UiLocale::Ko, Screen::Assistant(AssistantCase::Open));
    for text in [
        "남은 질문: 4",
        "이 세션의 질문·제안·점검은 모두 이 한도를 씁니다. 한도는 관리자가 정하며 자동으로 늘지 않습니다.",
        "내 질문",
        "비공개 AI 응답",
        "Q&#38;A 1 공유",
        "Q&#38;A 1에 대해 전문가에게 묻기",
        "통찰과 요약",
        "비공개 통찰 쓰기",
        "요약 만들기",
        "통찰 1",
        "통찰 1 공유",
        "AI 요약 1",
        "사용한 입력",
        "요약 1 공유",
        "생성된 내용(검증 아님)",
    ] {
        assert!(open.contains(text), "{text}: {open}");
    }
    // One way to share: no selection or review of it in the panel.
    for text in [
        "공유할 Q&#38;A 1 선택",
        "공유할 통찰 1 선택",
        "공유할 요약 1 선택",
        "공유할 항목을 하나 이상 고르세요.",
    ] {
        assert!(!open.contains(text), "{text}: {open}");
    }
    // The budget spent and the session paused.
    let exhausted = render(UiLocale::Ko, Screen::Assistant(AssistantCase::Exhausted));
    for text in [
        "질문 예산을 모두 썼습니다. 미해결 질문이 남아 있습니다.",
        "세션 재개",
        "새 질문 한도가 아직 설정되지 않았습니다. 관리자에게 한도 상향을 요청하세요.",
    ] {
        assert!(exhausted.contains(text), "{text}: {exhausted}");
    }
    // Every form with its problems.
    let problems = render(UiLocale::Ko, Screen::Assistant(AssistantCase::Problems));
    for text in [
        "제출하지 않았습니다: 고칠 항목이 1개 있습니다.",
        "질문을 입력하세요",
        "통찰을 입력하세요",
        "요약할 Q&#38;A를 하나 이상 고르세요",
        "요약할 Q&#38;A",
        "첨부할 자료(선택)",
        "자료 첨부: Public evidence",
        "통찰 저장",
        "요약을 만들면 사안의 제목과 목적, 여기서 볼 수 있는 주장·조건·이의, 고른 질문과 답, 고른 자료의 본문이 이 사안의 데이터 처리 승인에 따라 외부 모델 제공자 OpenAI로 전송됩니다.",
    ] {
        assert!(problems.contains(text), "{text}: {problems}");
    }
    // A refused question says its own sentence, for each refusal code the
    // server tells apart (an unusable answer, a changed topic, no AI for the
    // topic); the English value is the positive control below.
    let refusals = [
        (
            MessageCodeWire::AiUnavailable,
            "AI 모델이 쓸 수 있는 답을 주지 않았습니다. 질문 예산은 줄지 않았고, 질문은 그대로 있으니 다시 시도하세요.",
            "The AI model did not return a usable answer. No question was used;",
        ),
        (
            MessageCodeWire::RequestConflict,
            "답을 준비하는 동안 사안이 바뀌었습니다. 질문 예산은 줄지 않았으니 다시 물어보세요.",
            "The topic changed while the answer was being prepared. No question was used;",
        ),
        (
            MessageCodeWire::Denied,
            "질문하지 않았습니다. 이 사안에서는 AI를 쓸 수 없습니다. 질문 예산은 줄지 않았습니다.",
            "Not asked: AI is not available for this topic. No question was used.",
        ),
    ];
    let refused: Vec<String> = refusals
        .iter()
        .map(|&(code, korean, _)| {
            let html = render(
                UiLocale::Ko,
                Screen::Assistant(AssistantCase::Refused(code)),
            );
            assert!(html.contains(korean), "{code:?}: {html}");
            html
        })
        .collect();
    // No English catalog value of this entry is left in any state (the
    // older markup of the expert-request and breadth-and-depth slots is
    // another entry's, and says nothing the catalog owns).
    for (state, html) in [
        ("none", &none),
        ("open", &open),
        ("exhausted", &exhausted),
        ("problems", &problems),
    ]
    .into_iter()
    .chain(refused.iter().map(|html| ("refused", html)))
    {
        assert_eq!(
            english_values_missing_from(html),
            Vec::<String>::new(),
            "{state}: {html}"
        );
    }
    // Positive control: the same panel in English does carry them.
    let english = render(UiLocale::En, Screen::Assistant(AssistantCase::Open));
    assert!(english.contains("Private AI facilitation"), "{english}");
    assert!(english.contains("Remaining questions: 4"), "{english}");
    for text in [
        "to OpenAI, the external model provider",
        "Advanced: facilitation mode",
        "General (no particular mode)",
        "More private tools",
    ] {
        assert!(english.contains(text), "{text}: {english}");
    }
    for (code, korean, english) in refusals {
        let refused = render(
            UiLocale::En,
            Screen::Assistant(AssistantCase::Refused(code)),
        );
        assert!(refused.contains(english), "{code:?}: {refused}");
        assert!(!refused.contains(korean), "{code:?}: {refused}");
    }
    assert!(
        !english_values_missing_from(&english).is_empty(),
        "{english}"
    );
}

/// 14.1: a question under way, in the panel, in Korean: the stage beside the
/// busy `Ask privately` in the status element and the seconds outside it,
/// both from the catalog, and no English value of the entry left. The same
/// panel in English is the positive control.
#[test]
fn the_question_under_way_renders_korean() {
    let korean = render(UiLocale::Ko, Screen::Assistant(AssistantCase::Progressing));
    assert!(
        korean.contains(
            "<span id=\"ask-ai-progress\" role=\"status\">AI 모델의 답을 기다리는 중</span><span class=\"form-progress__elapsed\">7초</span>"
        ),
        "{korean}"
    );
    assert!(korean.contains(">처리 중…</button>"), "{korean}");
    assert_eq!(
        english_values_missing_from(&korean),
        Vec::<String>::new(),
        "{korean}"
    );
    let english = render(UiLocale::En, Screen::Assistant(AssistantCase::Progressing));
    assert!(
        english.contains(
            "<span id=\"ask-ai-progress\" role=\"status\">Waiting for the AI model</span><span class=\"form-progress__elapsed\">7 seconds</span>"
        ),
        "{english}"
    );
    assert!(!english.contains("AI 모델의 답을 기다리는 중"), "{english}");
    // Nothing under way: the empty status element in the same place.
    let open = render(UiLocale::Ko, Screen::Assistant(AssistantCase::Open));
    assert!(
        open.contains("<span id=\"ask-ai-progress\" role=\"status\"></span></p>"),
        "{open}"
    );
    assert!(!open.contains("form-progress__elapsed"), "{open}");
}

/// 14.2: the check, the summary and the wording suggestion under way, each
/// with its stage on its own row right below its busy control (`처리 중…`),
/// the stage in the status element and the seconds outside it.
#[component]
fn JobsUnderWay() -> Element {
    use crate::assistant_forms::{SummaryDraft, SummaryFormView};
    use crate::breadth_depth::{BreadthDraft, BreadthFormView};
    use crate::form::tests::session_read;
    use crate::form::{Issues, ProgressShown};
    use crate::wording_suggestions::{ClarificationRequestState, WordingClarifications};
    use ideapot_wire::{JobKindWire, ProgressStageWire};
    let shown = |job, stage, elapsed_s| {
        Some(ProgressShown {
            job,
            stage,
            elapsed_s,
        })
    };
    let session = use_signal(|| Some(session_read()));
    let request = use_signal(move || ClarificationRequestState {
        pending: true,
        progress: shown(
            JobKindWire::WordingClarification,
            ProgressStageWire::ContextAssembly,
            0,
        ),
        waited: 2,
        ..ClarificationRequestState::default()
    });
    let confirm = use_signal(|| None::<u32>);
    let focus = use_signal(|| None::<String>);
    let away = use_signal(|| false);
    rsx! {
        BreadthFormView {
            base: "breadth-depth".to_owned(),
            draft: BreadthDraft::default(),
            issues: Issues::none(),
            status: None,
            busy: true,
            blocked_reason: None,
            progress: shown(JobKindWire::BreadthDepthCheck, ProgressStageWire::Recording, 11),
            waited: 1,
        }
        SummaryFormView {
            base: "sharing-summary".to_owned(),
            session: session_read(),
            materials: vec![],
            draft: SummaryDraft::default(),
            issues: Issues::none(),
            status: None,
            busy: true,
            blocked_reason: None,
            progress: shown(JobKindWire::ShareSummary, ProgressStageWire::Recording, 5),
            waited: 0,
        }
        WordingClarifications {
            topic_version: 7,
            wording_version: 1,
            viewer_related: true,
            session: Some(session),
            request,
            confirm,
            focus,
            away,
            adopt_blocked: false,
            editor_changed: false,
            onrequest: |_| {},
            onrecover: |_| {},
            onuse: |_| {},
            onreplace: |_| {},
        }
    }
}

#[component]
fn JobsUnderWayIn(locale: UiLocale) -> Element {
    use_context_provider(|| locale);
    rsx! { JobsUnderWay {} }
}

fn render_jobs_under_way(locale: UiLocale) -> String {
    let mut vdom = VirtualDom::new_with_props(JobsUnderWayIn, JobsUnderWayInProps { locale });
    vdom.rebuild_in_place();
    dioxus_ssr::render(&vdom)
}

/// 14.2: every job under way renders Korean: each stage sentence at its
/// control, the seconds in Korean, `처리 중…` on each busy control, and no
/// English value of the entry left. The same render in English is the
/// positive control.
#[test]
fn every_job_under_way_renders_korean() {
    let korean = render_jobs_under_way(UiLocale::Ko);
    for line in [
        "<span id=\"breadth-depth-progress\" role=\"status\">점검 결과를 확인하고 저장하는 중</span><span class=\"form-progress__elapsed\">12초</span>",
        "<span id=\"sharing-summary-progress\" role=\"status\">요약을 확인하고 저장하는 중</span><span class=\"form-progress__elapsed\">5초</span>",
        "<span id=\"wording-clarification-progress\" role=\"status\">사안 맥락을 모으는 중</span><span class=\"form-progress__elapsed\">2초</span>",
    ] {
        assert!(korean.contains(line), "{line}: {korean}");
    }
    assert_eq!(
        korean
            .matches("<span class=\"action-control__text\">처리 중…</span></button>")
            .count(),
        3,
        "{korean}"
    );
    // Each busy control keeps its idle label's box: both labels ride along.
    for idle in ["점검 실행", "요약 만들기"] {
        assert!(
            korean.contains(&format!(
                "data-idle-label=\"{idle}\" data-busy-label=\"처리 중…\""
            )),
            "{idle}: {korean}"
        );
    }
    assert_eq!(
        english_values_missing_from(&korean),
        Vec::<String>::new(),
        "{korean}"
    );
    let english = render_jobs_under_way(UiLocale::En);
    for line in [
        "role=\"status\">Checking and saving the check</span><span class=\"form-progress__elapsed\">12 seconds</span>",
        "role=\"status\">Checking and saving the summary</span><span class=\"form-progress__elapsed\">5 seconds</span>",
        "role=\"status\">Gathering the topic context</span><span class=\"form-progress__elapsed\">2 seconds</span>",
    ] {
        assert!(english.contains(line), "{line}: {english}");
    }
    assert_eq!(
        english
            .matches("<span class=\"action-control__text\">Working…</span></button>")
            .count(),
        3,
        "{english}"
    );
    assert!(!english.contains("처리 중…"), "{english}");
}

#[test]
fn the_sharing_group_and_the_preview_render_korean() {
    let group = render(UiLocale::Ko, Screen::SharingGroup);
    for text in [">공유</h3>", "aria-label=\"내 공유\"", "내 공유를 읽는 중…"] {
        assert!(group.contains(text), "{text}: {group}");
    }
    assert_eq!(
        english_values_missing_from(&group),
        Vec::<String>::new(),
        "{group}"
    );
    for blocked in [false, true] {
        let preview = render(UiLocale::Ko, Screen::Preview(blocked));
        for text in [
            "선택한 공유 내용",
            "Q&#38;A · 원본 · 작성: tracer_owner",
            "수신자·범위·권한",
            "<dt>범위</dt><dd>이 사안</dd><dt>권한</dt><dd>읽기</dd>",
            "나중에 공유를 중단하면 이후 읽기는 현재 권한을 따릅니다. 이미 읽은 내용은 회수되지 않습니다.",
            "공유되지 않음: 고르지 않은 통찰 1개",
            // The member's other items, to add to what is shared.
            "<legend class=\"input-control__label\">함께 공유</legend>",
            "공유할 통찰 1 선택",
            "공유할 요약 1 선택",
            ">수정으로 돌아가기</button>",
            ">취소</button>",
        ] {
            assert!(preview.contains(text), "blocked={blocked}: {text}: {preview}");
        }
        if blocked {
            for text in [
                "공유할 수 없음 — 수신자가 입력 하나에 접근할 수 없습니다",
                "수신자에서 tracer_observer 빼기",
                "tracer_observer은(는) AI 요약 1의 입력인 “Notes”에 접근할 수 없습니다.",
            ] {
                assert!(preview.contains(text), "{text}: {preview}");
            }
        } else {
            assert!(
                preview.contains("모든 수신자가 선택한 내용의 모든 입력에 접근할 수 있습니다."),
                "{preview}"
            );
            assert!(preview.contains(">공유</button>"), "{preview}");
        }
        assert_eq!(
            english_values_missing_from(&preview),
            Vec::<String>::new(),
            "blocked={blocked}: {preview}"
        );
    }
    // Read again for a change of the topic, after a share that found the
    // preview changed: both sentences in Korean.
    let updating = render(UiLocale::Ko, Screen::PreviewUpdating);
    for text in [
        "사안이 바뀌어 공유하기 전에 미리보기를 새로 불러오는 중입니다.",
        "사안의 다른 변경으로 미리보기가 바뀌었습니다. 바뀐 미리보기를 확인하고 다시 공유하세요.",
    ] {
        assert!(updating.contains(text), "{text}: {updating}");
    }
    assert_eq!(
        english_values_missing_from(&updating),
        Vec::<String>::new(),
        "{updating}"
    );
    // Positive control: the English preview carries the English sentences.
    let english = render(UiLocale::En, Screen::Preview(false));
    assert!(
        english.contains("Recipients, scope and permission"),
        "{english}"
    );
    let english = render(UiLocale::En, Screen::PreviewUpdating);
    for text in [
        "Also share",
        "The topic changed; this preview is being updated before you can share.",
        "This preview changed after another update in the topic.",
    ] {
        assert!(english.contains(text), "{text}: {english}");
    }
    assert!(
        !english_values_missing_from(&english).is_empty(),
        "{english}"
    );
}

#[test]
fn loaded_shares_name_their_kind_and_generated_title_in_korean() {
    let ko = render(UiLocale::Ko, Screen::Shares);
    // Received: the kind in the heading and the line under the title, and
    // the title the server generates for a kind, by the catalog's word.
    for text in [
        "<h4>tracer_owner가 공유한 통찰</h4>",
        "<h4>tracer_owner가 공유한 AI 요약</h4>",
        "<h4>tracer_owner가 공유한 자료</h4>",
        "<h4>통찰</h4>",
        "<h4>AI 요약</h4>",
        "<p>통찰 · 작성: tracer_owner</p>",
        "<p>자료 · 작성: tracer_owner</p>",
        // Own shares: the kind in the line, the content as written.
        "통찰: 비용 담당자가 비어 있음 — observer와 공유함",
        "AI 요약: 요약 본문 — observer와 공유함",
        "자료: 회의 메모 — observer와 공유함",
        // A real material title is the member's own and stays as written.
        "<h4>Insight</h4>",
    ] {
        assert!(ko.contains(text), "{text}: {ko}");
    }
    // No server token stands for a kind: the one `<h4>Insight</h4>` is the
    // material titled so, and no heading names a summary in English.
    assert_eq!(ko.matches("<h4>Insight</h4>").count(), 1, "{ko}");
    for english in [
        "AI summary",
        "Insight ·",
        "Material ·",
        "Insight:",
        "Material:",
        "shared by",
    ] {
        assert!(!ko.contains(english), "{english}: {ko}");
    }
    // Positive control: English keeps the server's words.
    let en = render(UiLocale::En, Screen::Shares);
    for text in [
        "<h4>Insight shared by tracer_owner</h4>",
        "<h4>AI summary shared by tracer_owner</h4>",
        "<p>Insight · by tracer_owner</p>",
        "Insight: The cost owner is open — shared with observer",
    ] {
        assert!(en.contains(text), "{text}: {en}");
    }
}

/// A sent share of a material whose deletion was requested arrives as a
/// closed unavailable state; each language shows the catalog's sentence.
#[test]
fn sent_share_unavailable_is_the_catalogs_sentence_in_each_language() {
    let ko = render(UiLocale::Ko, Screen::SentShareUnavailable);
    for english in [
        "The original text",
        "no longer available",
        "Unavailable material",
        "Material:",
    ] {
        assert!(!ko.contains(english), "{english}: {ko}");
    }
    let unavailable = "자료: 이 자료의 원문은 더 이상 이용할 수 없습니다. — observer와 공유함";
    assert!(ko.contains(unavailable), "{unavailable}: {ko}");
    // The ordinary shares' excerpts are unchanged.
    for text in [
        "통찰: 비용 담당자가 비어 있음 — observer와 공유함",
        "통찰: The cost owner is open — observer와 공유함",
    ] {
        assert!(ko.contains(text), "{text}: {ko}");
    }
    // Positive control: English.
    let en = render(UiLocale::En, Screen::SentShareUnavailable);
    for text in [
        "Material: The original text of this material is no longer available. — shared with observer",
        "Insight: 비용 담당자가 비어 있음 — shared with observer",
        "Insight: The cost owner is open — shared with observer",
    ] {
        assert!(en.contains(text), "{text}: {en}");
    }
    for korean in ["이 자료의 원문", "자료:"] {
        assert!(!en.contains(korean), "{korean}: {en}");
    }
}

#[test]
fn the_previews_numbered_titles_are_the_catalogs_in_korean_by_item_kind() {
    let ko = render(UiLocale::Ko, Screen::PreviewTitles);
    for text in [
        "<h4>통찰 1</h4>",
        "<h4>AI 요약 2</h4>",
        // A Q&A's number reads the same in both languages.
        "<h4>Q&#38;A 3</h4>",
        // The material is titled as its owner wrote it, though it reads like an insight's.
        "<h4>Insight 1</h4>",
        "<p>통찰 · 작성: tracer_owner</p>",
        "<p>자료 · 작성: tracer_owner</p>",
    ] {
        assert!(ko.contains(text), "{text}: {ko}");
    }
    assert_eq!(ko.matches("<h4>Insight 1</h4>").count(), 1, "{ko}");
    assert!(!ko.contains("AI summary"), "{ko}");
    // Positive control: English shows the server's words for all of them.
    let en = render(UiLocale::En, Screen::PreviewTitles);
    assert_eq!(en.matches("<h4>Insight 1</h4>").count(), 2, "{en}");
    for text in ["<h4>AI summary 2</h4>", "<h4>Q&#38;A 3</h4>"] {
        assert!(en.contains(text), "{text}: {en}");
    }
}

#[test]
fn the_received_shares_and_the_header_button_render_korean() {
    let received = render(UiLocale::Ko, Screen::Received);
    assert!(
        received.contains("aria-label=\"나에게 공유됨\""),
        "{received}"
    );
    assert!(received.contains(">나에게 공유됨</h3>"), "{received}");
    assert!(received.contains("공유된 내용을 읽는 중…"), "{received}");
    assert_eq!(
        english_values_missing_from(&received),
        Vec::<String>::new(),
        "{received}"
    );
    let header = render(UiLocale::Ko, Screen::Header);
    assert!(header.contains(">개인 질문</button>"), "{header}");
    assert!(
        header.contains("aria-controls=\"private-facilitator\""),
        "{header}"
    );
    assert_eq!(
        english_values_missing_from(&header),
        Vec::<String>::new(),
        "{header}"
    );
    // 12.25 S5: the meta line carries the area and the versions in Korean,
    // and the bar's controls are Korean too.
    assert!(
        header.contains(
            "<p class=\"type-meta context-header__meta\"><span>근거와 주장</span>\
             <span class=\"visually-hidden\">버전:</span>\
             <span class=\"context-header__versions\">목적 v1 · 사안 v1</span></p>"
        ),
        "{header}"
    );
    let bar = &header[header
        .find("class=\"context-header__bar\"")
        .expect("the bar")..];
    assert!(bar.contains(">다시 읽기</button>"), "{bar}");
    // Positive control: English.
    let english = render(UiLocale::En, Screen::Received);
    assert!(english.contains("Reading shared content…"), "{english}");
    let english = render(UiLocale::En, Screen::Header);
    assert!(english.contains(">Private questions</button>"), "{english}");
    assert!(
        english.contains("<span class=\"context-header__versions\">Purpose v1 · Topic v1</span>"),
        "{english}"
    );
}

/// Every state of the expert requests, the check and the suggestions the
/// Korean render is checked in. The data is neutral (no English of its own),
/// so any English left in the render is the catalog's.
#[component]
fn ExpertSurfacesScreen() -> Element {
    use crate::breadth_depth::{
        AreaDraft, BreadthDepthResult, BreadthDraft, BreadthField, BreadthFormView,
    };
    use crate::expert_forms::{
        AnswerDraft, AnswerField, Candidates, DeclineDraft, ExpertAnswerFormView,
        ExpertAnswerPreviewView, ExpertDeclineFormView, ExpertField, ExpertPreviewView,
        ExpertRequestDraft, ExpertRequestFormView,
    };
    use crate::expert_records::{
        IncomingExpertRequestSection, IncomingForm, IncomingOutcome, SentNotice,
        SentRequestsSection,
    };
    use crate::form::tests::{fixtures, session_read};
    use crate::form::{FormStatus, Issue, Issues};
    use crate::key_questions::{KeyQuestionProposals, ReviewDraft, ReviewField, ReviewFormView};
    use crate::wording_suggestions::{ClarificationRequestState, WordingClarifications};
    use ideapot_kernel::Uuid;
    use ideapot_wire::{
        ExpertRequestStatusWire, ExpertRequestWire, ExpertResponseStateWire, ExpertResponseWire,
        IncomingExpertRequestWire, KeyQuestionProposalsWire, ProposalStatusWire,
        ProposedKeyQuestionWire, WordingClarificationRequestWire, WordingClarificationWire,
    };
    provide_assistance_contexts();
    let frame = crate::test_support::provide_frame(&fixtures::topic_data(vec![]));
    let id = |n: u128| Uuid::from_u128(n);
    let answered = |state, answer: Option<&str>| ExpertResponseWire {
        state,
        answer: answer.map(Into::into),
        note: None,
        responded_at_micros: Some(1_000_000),
        context_topic_version: Some(7),
        available: true,
    };
    let sent = |n: u128, status, response| ExpertRequestWire {
        request_id: id(n).to_string(),
        session_id: id(900).to_string(),
        topic_id: id(901).to_string(),
        recipient_id: id(902).to_string(),
        question: "본문".into(),
        reason: "본문".into(),
        scope: "recipient".into(),
        context_topic_version: 4,
        source_turn_id: id(903).to_string(),
        status,
        blocked_by: None,
        remaining: 2,
        recipient_handle: Some("tracer_observer".into()),
        recipient_can_see: true,
        sent_at_micros: Some(2_000_000),
        response,
    };
    let incoming = |n: u128, response| IncomingExpertRequestWire {
        request_id: id(n).to_string(),
        requester: "tracer_owner".into(),
        question: "본문".into(),
        reason: "본문".into(),
        context_topic_version: 4,
        sent_at_micros: 2_000_000,
        response,
    };
    use_hook(|| {
        let mut notice = frame.expert.notice;
        notice.set(Some(SentNotice::Sent(id(1))));
        frame.expert.show(id(12), IncomingForm::WithdrawAnswer);
        let mut outcome = frame.expert.incoming_outcome;
        outcome.set(Some(IncomingOutcome::Answered(id(12))));
        let mut session = frame.assistant.session;
        let mut with_check = session_read();
        with_check.breadth_depth_checks = vec![ideapot_wire::BreadthDepthCheckWire {
            check_id: id(20).to_string(),
            areas: vec![ideapot_wire::CheckAreaWire {
                label: "본문".into(),
                importance: ideapot_wire::AreaImportanceWire::High,
                requested: true,
                level: Some(ideapot_wire::CoverageLevelWire::Missing),
                note: Some("본문".into()),
            }],
            answer: with_check.turns[0].answer.clone(),
            missing_members: vec![ideapot_wire::MissingMemberPerspectiveWire {
                handle: "tracer_observer".into(),
            }],
            members_changed: true,
            records_used: ideapot_wire::RecordsUsedWire {
                perspective_records: 1,
                materials: 1,
                related_reasons: 1,
            },
            proposals: Some(KeyQuestionProposalsWire {
                status: ProposalStatusWire::Current,
                questions: vec![ProposedKeyQuestionWire {
                    proposal: 1,
                    question: "본문".into(),
                    misunderstandings: vec!["본문".into()],
                }],
                adopted_for_topic_version: Some(7),
                replaces_current: true,
            }),
        }];
        session.set(Some(with_check));
    });
    let candidates = Candidates {
        list: vec![ideapot_wire::ExpertCandidateWire {
            member_id: id(11).to_string(),
            handle: "tracer_observer".into(),
            reason: "본문".into(),
        }],
        loaded: true,
        failed: false,
    };
    let three = Issues::new(vec![
        Issue {
            field: ExpertField::Recipient,
            message: Msg::ExpertRecipientRequired,
        },
        Issue {
            field: ExpertField::Question,
            message: Msg::ExpertQuestionRequired,
        },
        Issue {
            field: ExpertField::Reason,
            message: Msg::ExpertReasonRequired,
        },
    ]);
    let areas = BreadthDraft {
        session_id: id(7).to_string(),
        areas: vec![
            AreaDraft {
                uid: 0,
                label: String::new(),
                high: false,
            },
            AreaDraft {
                uid: 1,
                label: String::new(),
                high: true,
            },
        ],
        next_uid: 2,
    };
    let area_issues = Issues::new(vec![
        Issue {
            field: BreadthField::Area(0),
            message: Msg::AreaNameRequired { i: 1 },
        },
        Issue {
            field: BreadthField::Area(1),
            message: Msg::AreasDistinct,
        },
    ]);
    let review = ReviewDraft {
        session_id: id(7).to_string(),
        check_id: id(20).to_string(),
        questions: vec![crate::key_questions::QuestionDraft {
            proposal: 1,
            included: false,
            text: String::new(),
        }],
    };
    let proposals = KeyQuestionProposalsWire {
        status: ProposalStatusWire::Current,
        questions: vec![ProposedKeyQuestionWire {
            proposal: 1,
            question: "본문".into(),
            misunderstandings: vec!["본문".into()],
        }],
        adopted_for_topic_version: None,
        replaces_current: true,
    };
    let clarification = WordingClarificationWire {
        number: 1,
        topic_version: 7,
        wording_version: 1,
        unchanged: false,
        wording: "본문".into(),
        conditions: None,
        uncertainty: None,
        change_points: vec![ideapot_wire::MeaningChangePointWire {
            field: ideapot_wire::ClarifiedFieldWire::Wording,
            point: "본문".into(),
        }],
        premises_used: 1,
        premises_omitted: 2,
        perspective_omissions: None,
        stale: vec![ideapot_wire::AiStaleReasonWire::EvidenceRevised],
    };
    let suggestion_session = {
        let mut session = session_read();
        let mut current = clarification.clone();
        current.number = 2;
        current.stale = vec![];
        session.wording_clarifications = vec![clarification, current];
        session
    };
    let suggestions = use_signal(|| Some(suggestion_session));
    let request = use_signal(|| ClarificationRequestState {
        retry: Some(WordingClarificationRequestWire {
            session_id: id(7).to_string(),
            command_id: id(10).to_string(),
            topic_version: 7,
            wording_version: 1,
        }),
        pending: false,
        unknown: true,
        error: Some(Msg::WordingUnknown),
        ready: Some(1),
        progress: None,
        waited: 0,
    });
    let confirm = use_signal(|| Some(2));
    let focus = use_signal(|| None::<String>);
    let away = use_signal(|| false);
    rsx! {
        ExpertRequestFormView {
            base: "expert-request".to_owned(),
            draft: ExpertRequestDraft::default(),
            issues: three,
            status: Some(FormStatus::Invalid(3)),
            busy: false,
            candidates,
            prefilled: true,
            cancel_blocked: true,
        }
        ExpertPreviewView {
            base: "expert-request".to_owned(),
            topic_title: "본문".to_owned(),
            handle: "tracer_observer".to_owned(),
            related: "본문".to_owned(),
            question: "본문".to_owned(),
            reason: "본문".to_owned(),
            limit: Msg::ExpertLimitSpent,
            status: Some(FormStatus::Rejected(crate::test_support::refusal(MessageCodeWire::Denied))),
            busy: false,
        }
        SentRequestsSection {
            session_id: id(900).to_string(),
            requests: vec![
                sent(1, ExpertRequestStatusWire::Pending, None),
                sent(2, ExpertRequestStatusWire::Unresolved, None),
                sent(3, ExpertRequestStatusWire::Pending, Some(answered(ExpertResponseStateWire::Answered, Some("본문")))),
            ],
        }
        IncomingExpertRequestSection {
            topic_id: id(901).to_string(),
            requests: vec![
                incoming(11, None),
                incoming(12, Some(answered(ExpertResponseStateWire::Answered, Some("본문")))),
            ],
            failed: true,
            onretry: |_| {},
        }
        ExpertAnswerFormView {
            base: "answer".to_owned(),
            requester: "tracer_owner".to_owned(),
            draft: AnswerDraft::default(),
            issues: Issues::new(vec![Issue { field: AnswerField::Answer, message: Msg::AnswerRequired }]),
            status: Some(FormStatus::Invalid(1)),
            busy: false,
        }
        ExpertAnswerPreviewView {
            base: "answer".to_owned(),
            requester: "tracer_owner".to_owned(),
            question: "본문".to_owned(),
            answer: "본문".to_owned(),
            status: Some(FormStatus::Unknown),
            busy: false,
        }
        ExpertDeclineFormView {
            base: "decline".to_owned(),
            requester: "tracer_owner".to_owned(),
            draft: DeclineDraft::default(),
            status: Some(FormStatus::Rejected(crate::test_support::refusal(MessageCodeWire::Denied))),
            busy: false,
        }
        BreadthFormView {
            base: "breadth-depth".to_owned(),
            draft: areas,
            issues: area_issues,
            status: Some(FormStatus::Invalid(2)),
            busy: false,
            blocked_reason: Some(Msg::BudgetExhausted),
        }
        BreadthDepthResult {
            number: 1,
            check: (frame.assistant.session)().expect("a session").breadth_depth_checks[0].clone(),
            onfollow: |_| {},
        }
        ReviewFormView {
            base: "key-question-review-1".to_owned(),
            proposals,
            draft: review,
            issues: Issues::new(vec![Issue { field: ReviewField::Included, message: Msg::IncludeAtLeastOne }]),
            status: Some(FormStatus::Rejected(crate::test_support::refusal(MessageCodeWire::ProposalsOutOfDate))),
            busy: false,
        }
        KeyQuestionProposals {
            number: 1,
            check_id: id(20).to_string(),
            proposals: (frame.assistant.session)().expect("a session").breadth_depth_checks[0].proposals.clone(),
        }
        WordingClarifications {
            topic_version: 7,
            wording_version: 1,
            viewer_related: true,
            session: Some(suggestions),
            request,
            confirm,
            focus,
            away,
            adopt_blocked: false,
            editor_changed: true,
            onrequest: |_| {},
            onrecover: |_| {},
            onuse: |_| {},
            onreplace: |_| {},
        }
    }
}

/// The five components of the expert requests, the checks and the wording
/// suggestions render Korean in every state, and none of their English
/// catalog values is left.
#[test]
fn the_expert_and_check_surfaces_render_korean() {
    let html = render(UiLocale::Ko, Screen::ExpertSurfaces);
    for text in [
        // The request form, its preview and the problems.
        "제출하지 않았습니다: 고칠 항목이 3개 있습니다.",
        "받는 사람을 고르세요",
        "전문가에게 물을 질문을 입력하세요",
        "묻는 이유를 입력하세요",
        "AI 후속 제안으로 채웠습니다. 미리보기 전에 고치세요.",
        "관련 이유: 본문",
        "먼저 이전 요청을 바꾸지 않고 보내 확인하세요.",
        ">요청 미리보기</h4>",
        "사안: 본문",
        "받는 사람: tracer_observer",
        "볼 수 있는 사람: 나와 tracer_observer만",
        "지금은 보내지 않습니다: 질문 한도를 모두 썼습니다.",
        "요청을 보내지 못했습니다. 글은 그대로 있으니 확인하고 다시 시도하세요.",
        ">요청 보내기</button>",
        ">요청 고치기</button>",
        // The owner's list.
        ">보낸 전문가 요청</h3>",
        "tracer_observer에게 요청을 보냈습니다.",
        "대기 중 — tracer_observer님이 이 요청을 볼 수 있습니다. 아직 응답이 없습니다.",
        "미해결 — 보낼 준비가 되었습니다.",
        "tracer_observer의 전문가 답 · 내 이해 확인이 아님",
        ">지금 보내기</button>",
        ">요청 철회</button>",
        // The recipient's list and its forms.
        ">나에게 온 전문가 요청</h2>",
        "각 요청은 나와 요청한 사람만 봅니다.",
        "전문가 요청을 불러오지 못했습니다.",
        "전문가 요청 다시 불러오기",
        "보낸 사람: tracer_owner",
        "대기 중 — 아직 기록된 응답이 없습니다.",
        ">답하기</button>",
        ">답할 수 없음</button>",
        "tracer_owner에게 답을 보냈습니다.",
        "답함 — tracer_owner님이 내 답을 볼 수 있습니다.",
        "내 답을 철회할까요?",
        ">철회 확인</button>",
        ">답 유지</button>",
        "미리보기 전에 답을 쓰세요.",
        ">답 미리보기</h3>",
        "tracer_owner에게 남길 메모(선택)",
        ">답할 수 없음 확인</button>",
        "답을 보내지 못했습니다. 글은 그대로 있으니 다시 시도하세요.",
        // The breadth and depth check.
        "영역 1의 이름을 쓰거나 빼세요.",
        "영역 이름은 서로 달라야 합니다.",
        ">영역 더하기</button>",
        ">점검 실행</span></button>",
        "질문 예산을 모두 썼습니다. 미해결 질문이 남아 있습니다.",
        ">폭과 깊이 점검 1</h3>",
        "다룸: 내가 볼 수 있는 기록에 없음",
        "중요도: 높음",
        "출처: 내가 정한 영역",
        "빠진 영역: 1개(내가 높음으로 표시한 것 1개).",
        "일부 관련 구성원의 관점이 빠져 있습니다.",
        "tracer_observer의 참여 이유 보기",
        "쓴 기록 — 관점 기록: 1, 자료: 1, 관련 구성원 이유: 1.",
        // The key question review.
        "질문을 하나 이상 넣거나 취소하세요.",
        "이 제안은 오래되었습니다. 현재 질문을 보려면 새 점검을 실행하세요.",
        ">나를 위한 핵심 질문 제안</h4>",
        "맥락 v7의 내 이해 확인에 더했습니다.",
        ">다시 검토</button>",
        // The wording suggestions.
        ">AI 문구 제안(비공개)</h3>",
        "내 비공개 세션에 남은 질문: 4",
        "제안 요청의 결과를 알 수 없습니다.",
        ">확인하려고 다시 요청</span></button>",
        "AI 제안 1 준비 완료. 나만 볼 수 있습니다.",
        "맥락 v7의 결정 문구 v1에 대한 AI 제안 1",
        "AI가 만듦(동의 아님)",
        "오래됨: 근거가 바뀌었습니다 — 사용하기 전에 다시 만드세요",
        "제안을 쓰려면 현재 문구에 대한 새 제안을 요청하세요.",
        ">제안 2 다듬기 편집기에 쓰기</button>",
        "제안 2 사용 시 저장하지 않은 내 다듬기가 바뀝니다.",
        ">바꾸기: 제안 2</button>",
        ">내 다듬기 유지</button>",
    ] {
        assert!(html.contains(text), "{text}: {html}");
    }
    // No English catalog value of this entry is left in the text of the render.
    assert_eq!(
        english_values_missing_from(&text_of(&html)),
        Vec::<String>::new(),
        "{html}"
    );
    // Positive control: the same surfaces in English do carry them.
    let english = render(UiLocale::En, Screen::ExpertSurfaces);
    for text in [
        "Not submitted: 3 fields need attention.",
        ">Request preview</h4>",
        ">Expert requests you sent</h3>",
        ">Expert requests for you</h2>",
        "Name area 1 or remove it.",
        "Include at least one question, or cancel.",
        ">AI wording suggestions (private)</h3>",
    ] {
        assert!(english.contains(text), "{text}: {english}");
    }
    assert!(
        !english_values_missing_from(&text_of(&english)).is_empty(),
        "{english}"
    );
}

/// Whether every message's Korean value is in the Korean render and its
/// English value is not, with the English render as the control.
fn assert_korean(korean: &str, english: &str, messages: Vec<Msg>) {
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    for msg in messages {
        let (korean_value, english_value) = (ko.get(msg.clone()), en.get(msg.clone()));
        assert!(
            english.contains(english_value.as_ref()),
            "English control: {msg:?}: {english}"
        );
        assert!(korean.contains(korean_value.as_ref()), "{msg:?}: {korean}");
        assert!(
            !korean.contains(english_value.as_ref()),
            "English left: {msg:?}: {korean}"
        );
    }
}

/// The same for one-word labels, as a control or a fact draws them.
fn assert_korean_labels(korean: &str, english: &str, messages: Vec<Msg>) {
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    for msg in messages {
        let (korean_value, english_value) = (ko.get(msg.clone()), en.get(msg.clone()));
        assert!(
            english.contains(&format!(">{english_value}<")),
            "English control: {msg:?}"
        );
        assert!(korean.contains(&format!(">{korean_value}<")), "{msg:?}");
        assert!(
            !korean.contains(&format!(">{english_value}<")),
            "English left: {msg:?}: {korean}"
        );
    }
}

/// The concepts screen with its nine forms open in their error state, in
/// Korean: the opening buttons, the form names, labels, choices, problems,
/// counts, source choices and who will see it are Korean, and none of their
/// English values is left; the member's words and the material titles stay
/// as they came. The English render is the control.
#[test]
fn the_concept_forms_open_with_problems_render_korean() {
    use crate::concept_forms::tests::render_screen_in;
    use crate::relation_list::tests::screen_read;
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    let korean = render_screen_in(screen_read(), ko, true);
    let english = render_screen_in(screen_read(), en, true);
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::CreateConceptOpen,
            Msg::AddMeaningOpen,
            Msg::CorrectMeaningOpen,
            Msg::RecordRelationOpen,
            Msg::CorrectRelationOpen,
            Msg::RetractRelationOpen,
            Msg::LinkMeaningOpen,
            Msg::CorrectLinkOpen,
            Msg::RetractLinkOpen,
            Msg::CreateConceptFormName,
            Msg::AddMeaningFormName,
            Msg::CorrectMeaningFormName,
            Msg::RecordRelationFormName,
            Msg::CorrectRelationFormName,
            Msg::RetractRelationFormName,
            Msg::LinkMeaningFormName,
            Msg::CorrectLinkFormName,
            Msg::RetractLinkFormName,
            Msg::MaterialCandidates,
            Msg::StatementCandidates,
            Msg::TermRequired,
            Msg::MeaningRequired,
            Msg::CorrectionReasonRequired,
            Msg::ChooseMeaning,
            Msg::ChooseRelationType,
            Msg::ChooseTarget,
            Msg::ConceptChangeReasonRequired,
            Msg::FormChooseExplicitly,
            Msg::TypeDependsOn,
            Msg::PublicConcept,
            Msg::PublicRelation,
            Msg::PublicRetract,
            Msg::FormInvalid(3),
            Msg::FormInvalid(2),
            Msg::FormInvalid(1),
            Msg::MaterialChoice {
                title: "Interview notes".into(),
                version: 1,
            },
            Msg::ConceptStatementChoice {
                number: 3,
                version: 1,
            },
            Msg::EndLabel {
                concept: 1,
                term: "Account".into(),
                meaning: 1,
                version: 2,
            },
        ],
    );
    assert_korean_labels(
        &korean,
        &english,
        vec![
            Msg::TermLabel,
            Msg::MeaningLabel,
            Msg::CorrectionReasonLabel,
            Msg::SourcesLabel,
            Msg::FromMeaningLabel,
            Msg::RelationTypeLabel,
            Msg::ToMeaningLabel,
            Msg::ConditionOptionalLabel,
            Msg::LinkedTargetLabel,
            Msg::TargetVersionLabel,
            Msg::ChangeReasonLabel,
        ],
    );
    // The member's words, the titles and the option values are as they came.
    for kept in [
        "A billing party, corrected",
        "Interview notes",
        "Account",
        "Invoices are monthly",
        "value=\"1-1-2\"",
        "value=\"depends_on\"",
        "value=\"claim-2-3\"",
    ] {
        assert!(korean.contains(kept), "{kept}: {korean}");
    }
}

/// The concepts screen itself in Korean: its heading, summary, records,
/// relations and links, their states and the ways to other areas; the
/// member's words stay as they came. The English render is the control.
#[test]
fn the_concepts_screen_renders_korean() {
    use crate::concept_forms::tests::render_screen_in;
    use crate::relation_list::tests::screen_read;
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    let korean = render_screen_in(screen_read(), ko, false);
    let english = render_screen_in(screen_read(), en, false);
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::ConceptsHeading,
            Msg::ConceptsDescription,
            Msg::ConceptsCount {
                concepts: 2,
                meanings: 3,
            },
            Msg::ConceptSeveralMeanings {
                term: "Account".into(),
                count: 2,
            },
            Msg::RelationsCount {
                active: 1,
                conditional: 1,
                retracted: 1,
            },
            Msg::LinksCount { links: 2 },
            Msg::RelationsNote,
            Msg::RelationsLinksHeading,
            Msg::ConceptHeading {
                number: 1,
                term: "Account".into(),
            },
            Msg::RecordedBy {
                handle: "owner".into(),
            },
            Msg::RelationHeading { number: 1 },
            Msg::LinkHeading { number: 1 },
            Msg::RelationVerbDependsOn,
            Msg::TargetPhraseClaim { number: 2 },
            Msg::OpenClaimsInTopic,
            Msg::OpenClientStatement { number: 4 },
            Msg::CorrectionImpactHeading,
            Msg::OpenRecordedChange,
            Msg::CreateConceptOpen,
            Msg::RecordRelationOpen,
            Msg::LinkMeaningOpen,
            Msg::CorrectRelationOpen,
            Msg::RetractLinkOpen,
        ],
    );
    assert_korean_labels(
        &korean,
        &english,
        vec![
            Msg::ConceptsSummaryHeading,
            Msg::PreviousVersions,
            Msg::RetractedState,
            Msg::RelationTypeLabel,
            Msg::LinkedTargetLabel,
            Msg::RecordedVersionLabel,
        ],
    );
    for kept in [
        "A billing party, corrected",
        "If invoices are monthly",
        "Recorded by mistake",
        "Invoices are monthly",
    ] {
        assert!(korean.contains(kept), "{kept}: {korean}");
    }
}

/// The text of the render: what is between its tags, which is what a person
/// reads (an identifier in an attribute is not text).
fn text_of(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut inside = false;
    for ch in html.chars() {
        match ch {
            '<' => inside = true,
            '>' => {
                inside = false;
                out.push(' ');
            }
            _ if !inside => out.push(ch),
            _ => {}
        }
    }
    out
}

/// The generated draft parts an impact row and a concept correction list
/// (S-09's draft lines, now the catalog's) in Korean; the server's cause and
/// the part's heading stay as they came. The English render is the control.
#[test]
fn generated_draft_lines_come_from_the_catalog() {
    use crate::impact_review::tests::render_draft_list;
    let ko = render_draft_list(Text::new(UiLocale::Ko));
    let mut from = 0;
    for part in [
        "PRD 초안 v2",
        "<p>영향받은 부분: Premises and evidence</p>",
        "<p>원인: Invariant 1 was revised: version 1 → 2.</p>",
        "산출물 초안 열기</a>",
        "<p>영향받은 부분: 미확정</p>",
    ] {
        let at = ko[from..]
            .find(part)
            .unwrap_or_else(|| panic!("{part} after {from}: {ko}"));
        from += at + part.len();
    }
    let en = render_draft_list(Text::new(UiLocale::En));
    for english in [
        "Affected part:",
        "Cause:",
        "Open the artifact draft",
        "draft v2",
    ] {
        assert!(en.contains(english), "control {english}: {en}");
        assert!(!ko.contains(english), "{english}: {ko}");
    }
}

/// The impact area in Korean: the summary (what to do, what changed), the
/// current decision state, the participation scope, the change rows, the
/// reconsiderations and the executions, their headings, lines and ways to
/// other areas; the members' words and the server's sentences stay as they
/// came. The English render is the control.
#[test]
fn the_impact_area_renders_korean() {
    use crate::impact_review::tests::{
        busy_review, executions_waiting, render_area_with_attention,
    };
    use ideapot_wire::{AttentionCategoryWire, AttentionLinkWire, AttentionScreenWire};
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    // The viewer's one attention item that reaches the area: what it says is
    // the server's; what the area says around it is the catalog's.
    let mut item =
        crate::attention::fixtures::item("a", AttentionCategoryWire::ChangesAffectingMe, 1_000_000);
    item.links = vec![AttentionLinkWire {
        label: "Review the impact".into(),
        anchor: "impact-change-v5".into(),
        screen: AttentionScreenWire::Impact,
    }];
    let attention = crate::attention::fixtures::list(
        Some(item.topic_id),
        crate::attention::fixtures::immediate(),
        vec![item],
    );
    let render = |t| {
        render_area_with_attention(
            t,
            Some(busy_review()),
            Some(executions_waiting()),
            Some(attention.clone()),
        )
    };
    let (korean, english) = (render(ko), render(en));
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::ActionRecheck { topic_version: 9 },
            Msg::AttentionIntro,
            Msg::AttentionReason("Reason a.".into()),
            Msg::AttentionImpact("Impact a.".into()),
            Msg::AttentionAction("Action a.".into()),
            Msg::AttentionSince(crate::workbench::utc(1_000_000, &en)),
            Msg::AttentionUnread,
            Msg::AttentionMarkRead,
            Msg::AttentionImportanceNormal,
            Msg::AttentionCategoryChanges,
            Msg::ChangesLine {
                changes: 1,
                newest: 5,
            },
            Msg::ClaimsLine {
                claims: 5,
                review: 3,
            },
            Msg::ExecutionsLine {
                halted: 1,
                needed: 1,
            },
            Msg::PeopleLine { members: 3 },
            Msg::ObjectionsLine { objections: 1 },
            Msg::ImpactUncaused,
            Msg::ScopeRule,
            Msg::ChangeHeadingRange { first: 5, last: 6 },
            Msg::ScopeObjectionTitle {
                number: 2,
                objector: "consultant".into(),
            },
            Msg::ScopeReviewing {
                objector: "consultant".into(),
            },
            Msg::ReconsiderationRecordOpen {
                reconsideration: 1,
                official_version: 1,
                opened: 5,
            },
            Msg::ExecutionsSeparate,
            Msg::ExecutionStateHalted,
            Msg::LinkedArtifactAffected {
                number: 1,
                version: 1,
            },
            Msg::OfficialStillCurrent,
        ],
    );
    assert_korean_labels(
        &korean,
        &english,
        vec![
            Msg::ImpactReviewHeading,
            Msg::AttentionHeading,
            Msg::ImpactChangedHeading,
            Msg::ImpactCurrentHeading,
            Msg::ScopeHeading,
            Msg::AffectedClaimsHeading,
            Msg::ImpactReconsiderationHeading,
            Msg::OpenClaim,
            Msg::OpenUnderstandingAndStance,
            Msg::OpenDecisionAndConsensus,
            Msg::OpenTheExecution,
            Msg::RequiredJudgesHeading,
        ],
    );
    // The causes, the claims' words and the handles are as they came.
    for kept in [
        "“Pilot log” changed from v1 to v2.",
        "Claim 10",
        "consultant",
        "Second team dropped",
    ] {
        assert!(korean.contains(kept), "{kept}: {korean}");
    }
}

/// The seven S-09 forms open with the problems of an empty submit, in
/// Korean: the opening buttons, the form names, labels, hints, choices,
/// problems, counts, submits and who will see it are Korean, and none of
/// their English values is left; the choice values (the server's tokens) and
/// the handles stay as they are. The English render is the control.
#[test]
fn the_seven_impact_forms_open_with_problems_render_korean() {
    use crate::impact_forms::tests::render_forms_in;
    use ideapot_wire::execution::ExecutionJudgmentWire;
    use ideapot_wire::ScopeJudgmentWire;
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    let korean = render_forms_in(ko);
    let english = render_forms_in(en);
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::RaiseScopeObjectionOpen,
            Msg::JudgeObjectionOpen,
            Msg::RegisterExecutionOpen,
            Msg::ProgressOpen,
            Msg::CompletionOpen,
            Msg::ExecutionJudgmentOpen,
            Msg::NoChangeOpen,
            Msg::RaiseScopeObjectionFormName,
            Msg::JudgeObjectionFormName { number: 1 },
            Msg::RegisterExecutionFormName,
            Msg::ProgressFormName,
            Msg::CompletionFormName,
            Msg::ExecutionJudgmentFormName,
            Msg::NoChangeFormName,
            Msg::RaiseScopeObjectionSubmit,
            Msg::JudgeObjectionSubmit,
            Msg::ProgressSubmit,
            Msg::CompletionSubmit,
            Msg::RaiseScopeObjectionHelp,
            Msg::JudgeObjectionHelp,
            Msg::RegisterLinksTo {
                official_version: 1,
            },
            Msg::ExecutionJudgmentNote,
            Msg::NoChangeHelp,
            Msg::ScopeImpactRequired,
            Msg::ScopeReasonRequired,
            Msg::ScopeChooseJudgment,
            Msg::JudgmentReasonRequired,
            Msg::ExecutionNameRequired,
            Msg::ExecutionDescriptionRequired,
            Msg::AssigneeRequired,
            Msg::ReversibilityRequired,
            Msg::ProgressNoteRequired,
            Msg::CompletionNoteRequired,
            Msg::ChooseJudgment,
            Msg::ReviewConditionRequired,
            Msg::NoChangeReasonRequired,
            Msg::ConditionsHint,
            Msg::FormInvalid(4),
            Msg::FormInvalid(3),
            Msg::FormInvalid(2),
            Msg::FormInvalid(1),
            Msg::ReversibilityUnclassifiedOption,
        ],
    );
    assert_korean_labels(
        &korean,
        &english,
        vec![
            Msg::ScopeImpactLabel,
            Msg::ScopeReasonLabel,
            Msg::ScopeJudgeReasonLabel,
            Msg::JudgmentLabel,
            Msg::ExecutionNameLabel,
            Msg::ExecutionDescriptionLabel,
            Msg::AssigneeLabel,
            Msg::ReversibilityLabel,
            Msg::ProgressNoteLabel,
            Msg::CompletionNoteLabel,
            Msg::ReasonLabel,
            Msg::RiskConditionsLabel,
            Msg::ReviewConditionLabel,
            Msg::NoChangeReasonLabel,
            Msg::Reversible,
            Msg::Irreversible,
            crate::participation_scope::judgment_text(ScopeJudgmentWire::Accept),
            crate::participation_scope::judgment_text(ScopeJudgmentWire::Reject),
            crate::execution_records::kind(ExecutionJudgmentWire::Maintain),
            crate::execution_records::kind(ExecutionJudgmentWire::Restrict),
            crate::execution_records::kind(ExecutionJudgmentWire::Stop),
            crate::execution_records::kind(ExecutionJudgmentWire::Resume),
        ],
    );
    // The choices' values are the server's tokens and the handle is as it came.
    for kept in [
        "value=\"accept\"",
        "value=\"reject\"",
        "value=\"reversible\"",
        "value=\"maintain\"",
        "tracer_observer",
    ] {
        assert!(korean.contains(kept), "{kept}: {korean}");
    }
}

/// The decision area's open reconsideration and its no-change confirmation
/// in Korean: the section's heading, lines and tally and the opening button
/// are Korean; the cause stays the server's sentence. The English render is
/// the control.
#[test]
fn the_decision_area_reconsideration_renders_korean() {
    use crate::impact_forms::tests::render_decision_in;
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    let korean = render_decision_in(ko);
    let english = render_decision_in(en);
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::ReconsiderationOpenFor {
                reconsideration: 1,
                official_version: 1,
            },
            Msg::ReconsiderationStatusLine {
                official_version: 1,
                agreed: 6,
            },
            Msg::ReconsiderationCloses { topic_version: 9 },
            Msg::TallyLine {
                confirmed: 0,
                required: 2,
                topic_version: 9,
            },
            Msg::NoChangeOpen,
            Msg::NoChangeFormName,
            Msg::NoChangeHelp,
        ],
    );
    assert_korean_labels(
        &korean,
        &english,
        vec![
            Msg::CausesHeading,
            Msg::NoChangeNeededHeading,
            Msg::NoChangeReasonLabel,
        ],
    );
    assert!(
        korean.contains("“Pilot log” changed at Topic v7."),
        "{korean}"
    );
}

/// The artifacts screen in Korean: the panel's heading, scope, summary,
/// official content and draft records are the catalog's Korean, and no
/// catalog English is left; the drafts' kinds, the parts and the server's
/// sentences stay as they came. The English render is the control.
#[test]
fn the_artifacts_screen_renders_korean() {
    use crate::artifact_panel::tests::render_area_in;
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    let korean = render_area_in(ko);
    let english = render_area_in(en);
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::ArtifactsBoundary,
            Msg::GenerateOpen,
            Msg::OpenOfficialContent,
            Msg::NotDeliveredLine { export: 1 },
            Msg::PrepareHandoff,
        ],
    );
    assert_korean_labels(
        &korean,
        &english,
        vec![
            Msg::ArtifactsHeading,
            Msg::ReviewHeading,
            Msg::StatusHeading,
            Msg::HandoffSummaryHeading,
            Msg::DraftsHeading,
        ],
    );
    // Left as they came: the generated sections' headings (`Unconfirmed`,
    // `Premises and evidence`), their lineage lines (`Premise claim ·
    // Conditional assumption · v1`, `Evidence · Verified fact · v3`,
    // `Agreed to the official wording · v2 · owner`) and the generated
    // text's own label quoted in the catalog's sentence.
    assert_eq!(
        s10_english_left(
            &korean,
            &[
                "Verified fact",
                "Conditional assumption",
                "Unconfirmed",
                "Agree",
                "wording",
                "Evidence",
                "Condition",
                "Premises",
                "Draft — not official content",
            ],
        ),
        Vec::<String>::new(),
        "{korean}"
    );
    // The scope sentence is Korean (its English has an apostrophe the
    // renderer escapes, so it is compared escaped).
    assert!(
        korean.contains(Text::new(UiLocale::Ko).get(Msg::ArtifactsScope).as_ref()),
        "{korean}"
    );
    assert!(
        english.contains(
            &Text::new(UiLocale::En)
                .get(Msg::ArtifactsScope)
                .replace('\'', "&#39;")
        ),
        "{english}"
    );
    assert!(!korean.contains("topic&#39;s official content"), "{korean}");
    // The kinds are the server's labels in both languages.
    for kept in ["PRD", "UX", "Epic", "Story"] {
        assert!(korean.contains(kept), "{kept}: {korean}");
    }
}

/// The five S-10 forms open in their error state in Korean (the generation,
/// an update, a mark, the choice of a handoff and a delivery statement),
/// with the shown preview, its permission panel, the execution area and the
/// records: the opening buttons, form names, labels, problems, counts,
/// submits, notes and the permission rows are Korean and none of their
/// English values is left; what the member typed, the items' titles and the
/// server's sentences stay as they came. The English render is the control.
#[test]
fn the_five_s10_forms_open_with_problems_and_the_preview_render_korean() {
    use crate::artifact_forms::tests::render_open_forms_in;
    use crate::handoff_forms::tests::render_screen_in;
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    let korean = format!("{}{}", render_open_forms_in(ko), render_screen_in(ko));
    let english = format!("{}{}", render_open_forms_in(en), render_screen_in(en));
    assert_korean(
        &korean,
        &english,
        vec![
            // The artifact forms.
            Msg::GenerateOpen,
            Msg::UpdateOpen,
            Msg::MarkOpen,
            Msg::GenerateFormName,
            Msg::UpdateFormName,
            Msg::MarkFormName,
            Msg::GenerateSubmit,
            Msg::UpdateSubmit {
                kind: "PRD".into(),
                version: 2,
            },
            Msg::MarkSubmit {
                kind: "PRD".into(),
                version: 2,
            },
            Msg::GenerateHelp,
            Msg::UpdateHelp,
            Msg::MarkHelp,
            Msg::ChooseDraftKind,
            Msg::MarkConfirmMissing,
            Msg::MarkConfirmLabel {
                kind: "PRD".into(),
                version: 2,
            },
            Msg::ReviewedRequest {
                kind: "PRD".into(),
                version: 2,
            },
            Msg::FormChooseExplicitly,
            Msg::FormUnknown,
            // The choice of a handoff.
            Msg::ChooseOpen,
            Msg::ChooseFormName,
            Msg::PreviewSubmit,
            Msg::TargetHelp,
            Msg::HandoffTargetRequired,
            Msg::HandoffPurposeRequired,
            Msg::HandoffNoItems,
            Msg::ItemConfirm,
            Msg::FormInvalid(3),
            // The preview, its permission panel and the execution area.
            Msg::ContextVersion { topic_version: 9 },
            Msg::HandoffPermissionHeading,
            Msg::PermIncludedValue,
            Msg::PermAllowsValue,
            Msg::PermCopiesValue,
            Msg::BundleSha { sha: SHA.into() },
            Msg::ExportNotice,
            Msg::ExportSubmit,
            // The records and the delivery statement of export 2.
            Msg::RecordsBoundary,
            Msg::NotRecordedDelivered,
            Msg::DeliveryOpen,
            Msg::DeliveryFormName { export: 2 },
            Msg::DeliverySubmit,
            Msg::DeliveryHelp,
            Msg::DeliveryAcknowledgement {
                prefix: "a".repeat(12),
            },
            Msg::DeliveryDateRequired,
            Msg::DeliveryConfirmFile,
            Msg::FormInvalid(2),
            Msg::FormInvalid(1),
            // The screen around them.
            Msg::HandoffScope,
            Msg::HandoffBoundary,
            Msg::BackToDrafts,
        ],
    );
    assert_korean_labels(
        &korean,
        &english,
        vec![
            Msg::DraftKindLabel,
            Msg::TargetLabel,
            Msg::HandoffPurposeLabel,
            Msg::DeliveredOnLabel,
            Msg::PermRecipient,
            Msg::PermIncluded,
            Msg::PermAllows,
            Msg::PermCopies,
            Msg::IncludedHeading,
            Msg::RecordsHeading,
            Msg::HandoffHeading,
        ],
    );
    // Left as they came: a part's heading (`Premises and evidence`), the
    // item's title (`Official record v2`) and lineage (`Lineage: …`), and the
    // Korean `묶음 SHA-256: …`.
    assert_eq!(
        s10_english_left(
            &korean,
            &["SHA-256: ", "Premises", "Official record", "Lineage"]
        ),
        Vec::<String>::new(),
        "{korean}"
    );
    // What the member typed and the server's titles stay as they came; the
    // kinds' values are the server's tokens.
    for kept in [
        "Implementation agent",
        "Plan the pilot",
        "Official record v2",
        "value=\"prd\"",
    ] {
        assert!(korean.contains(kept), "{kept}: {korean}");
    }
}

/// The bundle digest the handoff screen's preview shows.
const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// The catalog's English values left in an S-10 Korean render's text, apart
/// from `server`: words that are only parts of what the server or the
/// member wrote (a part's heading, a generated section's heading and its
/// lineage lines, an item's title and lineage) or of a Korean value.
fn s10_english_left(korean: &str, server: &[&str]) -> Vec<String> {
    english_values_missing_from(&visible_text(korean))
        .into_iter()
        .filter(|value| !server.contains(&value.as_str()))
        .collect()
}

/// The seven S-11 question and statement forms open in their error state in
/// Korean (a question, an opinion, an answer, a relay, a no response, a
/// correction and a later statement, two of them saying why they wait): the
/// opening buttons, form names, labels, problems, counts, submits, notes and
/// reasons are Korean and none of their English values is left; the
/// member's words stay as they came. The English render is the control.
#[test]
fn the_seven_s11_forms_open_with_problems_render_korean() {
    use crate::client_relay_forms::tests::render_open_forms_in;
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    let korean = render_open_forms_in(ko);
    let english = render_open_forms_in(en);
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::AskOpen,
            Msg::OpinionOpen,
            Msg::RelayOpen,
            Msg::NoResponseOpen,
            Msg::CorrectOpen,
            Msg::LaterOpen,
            Msg::PoseFormName,
            Msg::OpinionFormName,
            Msg::RelayFormName { question: 1 },
            Msg::NoResponseFormName { question: 1 },
            Msg::CorrectFormName,
            Msg::LaterFormName,
            Msg::FormInvalid(1),
            Msg::FormInvalid(2),
            Msg::FormInvalid(4),
            Msg::ClientQuestionEmpty,
            Msg::SpeakerEmpty,
            Msg::ChooseChannel,
            Msg::SaidOnFormat,
            Msg::RelayDateFormat,
            Msg::CheckDateFormat,
            Msg::NoResponseReasonEmpty,
            Msg::CorrectionReasonEmpty,
            Msg::SaveQuestion,
            Msg::RecordAnswer,
            Msg::RecordOpinion,
            Msg::RecordRelay,
            Msg::RecordNoResponse,
            Msg::CorrectRecord,
            Msg::RecordLater,
            Msg::PoseHelp,
            Msg::RelayHelp,
            Msg::NoResponseHelp { relay: 1 },
            Msg::LaterHelp { statement: 1 },
            Msg::ConfirmEarlierFirst,
            Msg::ClientNotRecorder,
            Msg::NoMarkCandidates,
        ],
    );
    assert_korean_labels(
        &korean,
        &english,
        vec![
            Msg::ClientQuestionField,
            Msg::SpeakerField,
            Msg::ChannelField,
            Msg::SaidOnField,
            Msg::RelayedOnField,
            Msg::CheckedOnField,
            Msg::NoResponseReasonField,
            Msg::CorrectionReasonField,
        ],
    );
    // The values with an apostrophe are compared as the renderer escapes them.
    for msg in [
        Msg::AnswerOpen,
        Msg::QuoteField,
        Msg::QuoteEmpty,
        Msg::ChangesLegend,
        Msg::ClientAnswerHelp,
        Msg::NothingToCorrect,
    ] {
        let english_value = en.get(msg.clone()).replace('\'', "&#39;");
        assert!(english.contains(&english_value), "English control: {msg:?}");
        assert!(
            korean.contains(ko.get(msg.clone()).as_ref()),
            "{msg:?}: {korean}"
        );
        assert!(
            !korean.contains(&english_value),
            "English left: {msg:?}: {korean}"
        );
    }
    // The member's words stay as typed (the correction starts from them).
    assert!(korean.contains("Yes."), "{korean}");
    for code in ["(S-0", "(S-1"] {
        assert!(!korean.contains(code), "{code}: {korean}");
    }
}

/// The result relay preview (open and invalid) with its form and the client
/// response form (every conditional field shown) open in their error state
/// in Korean: the opening buttons, preview headings and sentences, form
/// names, labels, choices, problems, counts, submits, notes and the wait
/// reason are Korean and none of their English values is left; the official
/// wording and the material title stay as they came. The English render is
/// the control.
#[test]
fn the_result_relay_and_client_response_forms_open_with_problems_render_korean() {
    use crate::client_relay_forms::tests::render_open_result_forms_in;
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    let korean = render_open_result_forms_in(ko);
    let english = render_open_result_forms_in(en);
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::ResultPreviewOpen,
            Msg::ResultPreviewHeading {
                official_version: 1,
            },
            Msg::PreviewWordingHeading,
            Msg::ConditionsHeading,
            Msg::UncertaintyHeading,
            Msg::PreviewCurrent,
            Msg::ResultBoundary,
            Msg::ResultExcluded,
            Msg::ResultPreviewInvalid,
            Msg::ClosePreview,
            Msg::RecordResultRelay,
            Msg::FormInvalid(2),
            Msg::FormInvalid(6),
            Msg::ChooseChannel,
            Msg::ResultDateFormat,
            Msg::ConfirmEarlierFirst,
            Msg::ClientConditionsEmpty,
            Msg::SaidBeforeRelay,
            Msg::ChooseRelation { review: 2 },
            Msg::ReviewReasonEmpty,
            Msg::RecordClientResponse,
            Msg::ReviewBindingPast {
                official_version: 1,
                relay: 1,
                current: 2,
            },
            Msg::ReviewBinding {
                official_version: 1,
                relay: 2,
            },
            Msg::OutcomeOptionAccepted,
            Msg::OutcomeOptionConditionallyAccepted,
            Msg::OutcomeOptionNotAccepted,
            Msg::OutcomeOptionChangeRequested,
            Msg::NoEvidenceOption,
            Msg::NoEvidenceCandidates,
            Msg::RelationLater,
            Msg::RelationCorrection { review: 2 },
            Msg::NoMarkCandidates,
        ],
    );
    assert_korean_labels(
        &korean,
        &english,
        vec![
            Msg::ChannelField,
            Msg::RelayedOnField,
            Msg::ConditionsField,
            Msg::SpeakerField,
            Msg::SaidOnField,
            Msg::EvidenceField,
            Msg::RelationField { review: 2 },
            Msg::ReviewReasonField,
        ],
    );
    // The values with an apostrophe are compared as the renderer escapes them.
    for msg in [
        Msg::ReviewOpen,
        Msg::ResultRelayFormName,
        Msg::ClientReviewFormName { relay: 1 },
        Msg::OutcomeField,
        Msg::ChooseOutcome,
        Msg::NoSuchEvidence,
        Msg::QuoteField,
        Msg::ReviewHelp,
        Msg::ReviewChangesLegend,
        Msg::ReviewChangesHelp,
    ] {
        let english_value = en.get(msg.clone()).replace('\'', "&#39;");
        assert!(english.contains(&english_value), "English control: {msg:?}");
        assert!(
            korean.contains(ko.get(msg.clone()).as_ref()),
            "{msg:?}: {korean}"
        );
        assert!(
            !korean.contains(&english_value),
            "English left: {msg:?}: {korean}"
        );
    }
    // The official wording and the material's title stay as they came.
    assert!(
        korean.contains("Archive every folder monthly (v1)."),
        "{korean}"
    );
    assert!(korean.contains("“Client mail” v2"), "{korean}");
    for code in ["(S-0", "(S-1"] {
        assert!(!korean.contains(code), "{code}: {korean}");
    }
}

/// The settings screen (both panels, a member who can edit, the topic's
/// default overriding the workspace's) and its three forms open in their
/// error state, in Korean: the headings, rows, values, notes, opening
/// buttons, form names, labels, choices, problems, counts and submits are
/// Korean and none of their English values is left. The English render is
/// the control.
#[test]
fn the_settings_screen_and_its_three_open_forms_render_korean() {
    use crate::settings_area::tests::render_screen_in;
    use crate::settings_forms::tests::render_open_forms_in;
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    let korean = format!("{}{}", render_screen_in(ko), render_open_forms_in(ko));
    let english = format!("{}{}", render_screen_in(en), render_open_forms_in(en));
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::SettingsScope,
            Msg::SharingDefaultsHeading,
            Msg::CanEditDefaults,
            Msg::PastContentValue,
            Msg::ScopeNote,
            Msg::WorkspaceDefaultOpen,
            Msg::TopicDefaultOpen,
            Msg::NotificationsHeading,
            Msg::NotificationsNote,
            Msg::NotificationsOpen,
            Msg::DissentValue,
            Msg::WorkspaceDefaultFormName,
            Msg::TopicDefaultFormName,
            Msg::NotificationsFormName,
            Msg::FormInvalid(1),
            Msg::ChooseSharingAudience,
            Msg::SaveWorkspaceDefault,
            Msg::SaveTopicDefault,
            Msg::SaveNotificationSettings,
            Msg::NotificationsDissentLine,
        ],
    );
    // The value with its source, as each catalog composes it.
    let english_default = en.get(Msg::DefaultWithSource {
        audience: en.get(Msg::AudienceTopicMembers).into_owned(),
        source: en.get(Msg::SourceTopicDefault).into_owned(),
    });
    assert!(english.contains(english_default.as_ref()), "{english}");
    assert!(!korean.contains(english_default.as_ref()), "{korean}");
    assert!(
        korean.contains(
            ko.get(Msg::DefaultWithSource {
                audience: ko.get(Msg::AudienceTopicMembers).into_owned(),
                source: ko.get(Msg::SourceTopicDefault).into_owned(),
            })
            .as_ref()
        ),
        "{korean}"
    );
    assert_korean_labels(
        &korean,
        &english,
        vec![
            Msg::SettingsHeading,
            Msg::WhoCanChange,
            Msg::PermissionDefault,
            Msg::WorkspaceDefaultRow,
            Msg::TopicDefaultRow,
            Msg::PastContentRow,
            Msg::ExpertRequestsRow,
            Msg::ChangesAffectingMeRow,
            Msg::DissentRow,
            Msg::AttentionDeliveryImmediate,
            Msg::DeliveryDailyLong,
            Msg::WorkspaceAudienceField,
            Msg::TopicAudienceField,
            Msg::AudienceOnlyMe,
            Msg::AudienceTopicMembers,
        ],
    );
    // No other English value of the catalog is left on the screen.
    assert_eq!(
        english_values_missing_from(&visible_text(&korean)),
        Vec::<String>::new()
    );
    for code in ["(S-0", "(S-1"] {
        assert!(!korean.contains(code), "{code}: {korean}");
    }
}

/// The client relay screen in Korean: its heading, scope, summary (counts,
/// waiting questions, sources, review line), record labels, sections and
/// opening buttons are Korean and none of their English values is left;
/// the client's words, speakers and handles stay as they came. The English
/// render is the control.
#[test]
fn the_client_relay_screen_renders_korean() {
    use crate::client_relay_area::tests::render_area_in;
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    let (korean, english) = (render_area_in(ko), render_area_in(en));
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::ClientRelayScope,
            Msg::RelaySummaryHeading,
            Msg::WaitingHeading,
            Msg::TeamQuestionLabel,
            Msg::QuestionsHeading,
            Msg::AskOpen,
            Msg::OpinionOpen,
        ],
    );
    // A sentence with an apostrophe is escaped in the markup: its Korean
    // value is there, its English value's head is not.
    assert!(
        korean.contains(ko.get(Msg::ClientRelayBoundary).as_ref()),
        "{korean}"
    );
    assert!(
        !korean.contains("A client statement is what the client said"),
        "{korean}"
    );
    assert!(
        english.contains("A client statement is what the client said"),
        "{english}"
    );
    for kept in ["Yes, folder one.", "Ms. Han"] {
        assert!(korean.contains(kept), "{kept}: {korean}");
    }
    for code in ["(S-0", "(S-1"] {
        assert!(!korean.contains(code), "{code}: {korean}");
    }
}

/// The overview's client relay line in Korean: the counts and the review
/// line are Korean and their English values are not left. The English
/// render is the control.
#[test]
fn the_overview_client_relay_line_renders_korean() {
    use crate::client_relay_area::tests::render_line_in;
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    let (korean, english) = (render_line_in(ko), render_line_in(en));
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::RelayCounts {
                questions: 2,
                unconfirmed: 2,
                no_response: 1,
                statements: 3,
            },
            Msg::ReviewLineNotRelayed {
                official_version: 1,
            },
        ],
    );
}

/// The impact area's client statement and client response blocks (S-09) in
/// Korean: the statement's label, who said it and how, who recorded it,
/// what it marks, the response's outcome and the ways to the client relay
/// are Korean and none of their English values is left; the client's words,
/// the speaker and the handles stay as they came. The English render is the
/// control.
#[test]
fn the_impact_client_statement_block_renders_korean() {
    use crate::impact_review::tests::{
        client_review_row, client_statement_row, current, render_area_in, review,
    };
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    let read = || {
        review(
            Some(current(true)),
            vec![client_statement_row(6), client_review_row(7)],
        )
    };
    let (korean, english) = (
        render_area_in(ko, Some(read()), None),
        render_area_in(en, Some(read()), None),
    );
    let said = |t: Text| Msg::ClientSaidBy {
        speaker: "Ms. Han, client PM".into(),
        channel: t.get(Msg::ChannelMeeting).into_owned(),
        date: crate::workbench::utc_date(86_400_000_000, &t),
    };
    assert!(korean.contains(ko.get(said(ko)).as_ref()), "{korean}");
    assert!(english.contains(en.get(said(en)).as_ref()), "{english}");
    assert!(!korean.contains(en.get(said(en)).as_ref()), "{korean}");
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::ClientAnswerLabel,
            Msg::ClientRecordedBy {
                recorder: "consultant".into(),
                topic_version: 5,
                at: crate::workbench::utc(3_000_000, &en),
            },
            Msg::MarkedAsChangedHeading,
            Msg::TargetClaimLine {
                text: "Claim 10".into(),
                version: 1,
            },
            Msg::OpenTheClientStatement,
            Msg::OutcomeChangeRequested {
                official_version: 1,
            },
            Msg::OpenTheClientResponse,
        ],
    );
    // A sentence with an apostrophe is escaped in the markup (and the
    // server's cause sentences name the response in English): its Korean
    // value is there.
    assert!(
        korean.contains(ko.get(Msg::ClientReviewResponse).as_ref()),
        "{korean}"
    );
    for kept in ["Ms. Han, client PM", "consultant"] {
        assert!(korean.contains(kept), "{kept}: {korean}");
    }
}

/// The retained requests of the client relay screen and of the settings
/// screen without their reads, in Korean: the block's heading and help, the
/// retained form's unknown status line and its submit are Korean and none
/// of their English values is left. The English render is the control.
#[test]
fn the_retained_request_blocks_render_korean() {
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    let korean = format!(
        "{}{}",
        crate::client_relay_forms::tests::render_retained_in(ko),
        crate::settings_area::tests::render_retained_in(ko)
    );
    let english = format!(
        "{}{}",
        crate::client_relay_forms::tests::render_retained_in(en),
        crate::settings_area::tests::render_retained_in(en)
    );
    for id in [
        "id=\"client-relay-retained-heading\"",
        "id=\"settings-retained-heading\"",
    ] {
        assert!(korean.contains(id), "{id}: {korean}");
    }
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::RetainedRequestsHeading,
            Msg::RetainedRequestsHelp,
            Msg::FormUnknown,
            Msg::SaveQuestion,
            Msg::SaveTopicDefault,
        ],
    );
}

/// Official records use the SSR locale just like the surrounding decision
/// screen. English is the positive control; member words are not translated.
#[test]
fn the_official_view_renders_korean() {
    use crate::official::tests::{catalog_cases, render_data_locale};
    for data in catalog_cases() {
        let korean = render_data_locale(data.clone(), UiLocale::Ko);
        let english = render_data_locale(data, UiLocale::En);
        assert!(korean.contains("공식 내용"), "{korean}");
        assert!(
            english.contains("Official content") || english.contains("No official content yet"),
            "control: {english}"
        );
        for (en, ko) in [
            ("No official content yet", "아직 공식 내용이 없습니다"),
            (
                "Official content records what every related member explicitly agreed to.",
                "공식 내용은 관련 구성원 모두가 명시적으로 동의한 것을 기록합니다.",
            ),
            ("Unresolved points in this topic", "이 사안의 미해결 점"),
            ("Open decision and consensus", "결정과 합의 열기"),
            ("Open in exploration view", "탐색 보기에서 열기"),
            ("Past official versions", "지난 공식 버전"),
        ] {
            if english.contains(en) {
                assert!(korean.contains(ko), "{ko}: {korean}");
                assert!(!korean.contains(en), "{en}: {korean}");
            }
        }
        if english.contains("Wording 2") {
            for preserved in [
                "Wording 2",
                "a former member",
                "Claim 1",
                "Conditional assumption",
            ] {
                assert!(korean.contains(preserved), "{preserved}: {korean}");
            }
        }
        assert!(!korean.contains("(S-"), "{korean}");
        assert!(!english.contains("(S-"), "{english}");
    }
}

/// The decision area after a change for a member who is not aligned at the
/// current version, and the understanding area's check form, in `locale`:
/// the change's heading and `Re-check now`, what `Agree` needs and its link,
/// the member states and the check's "I don't understand" choice (12.25).
fn decision_and_check_in(locale: UiLocale) -> (String, String) {
    use crate::member_states::tests::{agreement, check, decision, member, understanding};
    use crate::test_support::{render_topic_area, FrameReads, TopicArea, TopicRender};
    let mut read = agreement(vec![member("owner", true), member("observer", false)]);
    read.decision = Some(decision());
    read.context_change = Some(ideapot_wire::agreement::DecisionContextChangeWire {
        since_topic_version: 2,
        changes: vec![],
        other_topic_changes: false,
        reasons: vec![],
    });
    let mut mine = understanding();
    mine.my_checks = vec![check("Held", 3)];
    mine.key_questions = vec![ideapot_wire::understanding::KeyQuestionWire {
        question_id: ideapot_kernel::Uuid::from_u128(40),
        question: "Who signs?".into(),
        posed_by: "owner".into(),
        posed_at_micros: 0,
    }];
    let reads = FrameReads {
        understanding: Some(mine),
        agreement: Some(read),
        ..FrameReads::default()
    };
    let data = crate::form::tests::fixtures::topic_data(vec![]);
    (
        render_topic_area(
            TopicArea::Decision,
            data.clone(),
            reads.clone(),
            locale,
            TopicRender::default(),
        ),
        render_topic_area(
            TopicArea::Understanding,
            data,
            reads,
            locale,
            TopicRender::default(),
        ),
    )
}

#[test]
fn the_decision_change_and_what_agree_needs_render_korean() {
    let (korean, korean_check) = decision_and_check_in(UiLocale::Ko);
    let (english, english_check) = decision_and_check_in(UiLocale::En);
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::ContextChangeHeading { version: 3 },
            Msg::AgreeNeedsAlignment { version: 3 },
            Msg::AgreeCheckLink { version: 3 },
            Msg::StateHeld { version: 3 },
            Msg::StateLimit,
        ],
    );
    assert_korean_labels(&korean, &english, vec![Msg::RecheckAction]);
    // The change's `Re-check now` goes to another screen: a link, in both languages.
    for html in [&korean, &english] {
        assert!(html.contains("<a id=\"decision-recheck\""), "{html}");
        assert!(!html.contains("<button id=\"decision-recheck\""), "{html}");
    }
    // The check's choice: its label and its accessible name per question.
    for (msg, english_value) in [
        (Msg::MeaningUnclear, "I don&#39;t understand this question"),
        (
            Msg::MeaningUnclearFor {
                question: "Who signs?".into(),
            },
            "I don&#39;t understand this question: Who signs?",
        ),
    ] {
        assert!(english_check.contains(english_value), "{english_check}");
        let korean_value = Text::new(UiLocale::Ko).get(msg.clone()).into_owned();
        assert!(
            korean_check.contains(&korean_value),
            "{msg:?}: {korean_check}"
        );
        assert!(
            !korean_check.contains("understand this question"),
            "{korean_check}"
        );
    }
    // The read failure keeps "Not current"; the change never says it.
    assert!(!english.contains("Not current"), "{english}");
}

/// The understanding area's check with two questions, one of them without
/// text, in `locale`: the pager, its fallback label and the member's summary.
fn paged_check_in(locale: UiLocale) -> String {
    use crate::member_states::tests::{agreement, check, decision, member, understanding};
    use crate::test_support::{render_topic_area, FrameReads, TopicArea, TopicRender};
    let mut read = agreement(vec![member("owner", true), member("observer", false)]);
    read.decision = Some(decision());
    let mut mine = understanding();
    mine.my_checks = vec![check("Held", 3)];
    mine.key_questions = ["Who signs?", "?"]
        .iter()
        .zip(40u128..)
        .map(|(text, n)| ideapot_wire::understanding::KeyQuestionWire {
            question_id: ideapot_kernel::Uuid::from_u128(n),
            question: (*text).into(),
            posed_by: "owner".into(),
            posed_at_micros: 0,
        })
        .collect();
    let reads = FrameReads {
        understanding: Some(mine),
        agreement: Some(read),
        ..FrameReads::default()
    };
    render_topic_area(
        TopicArea::Understanding,
        crate::form::tests::fixtures::topic_data(vec![]),
        reads,
        locale,
        TopicRender::default(),
    )
}

#[test]
fn the_check_pager_its_fallback_and_the_summary_render_korean() {
    let korean = paged_check_in(UiLocale::Ko);
    let english = paged_check_in(UiLocale::En);
    assert_korean(
        &korean,
        &english,
        vec![
            Msg::CheckStepIndicator {
                current: 1,
                total: 2,
            },
            Msg::CheckNextQuestion,
            Msg::CheckPagerName,
            Msg::QuestionWithoutText,
            Msg::UnderstandingSummaryHeading,
            Msg::AgreeCheckLink { version: 3 },
        ],
    );
    assert_korean_labels(&korean, &english, vec![Msg::CheckNextQuestion]);
    // The fallback also names the unclear mark of the question without text.
    let (ko, en) = (Text::new(UiLocale::Ko), Text::new(UiLocale::En));
    for (text, value) in [(&korean, ko), (&english, en)] {
        let fallback = value.get(Msg::QuestionWithoutText).into_owned();
        let unclear = value
            .get(Msg::MeaningUnclearFor {
                question: fallback.clone(),
            })
            .into_owned();
        assert!(
            text.contains(&format!(">{fallback}</label>")),
            "{fallback}: {text}"
        );
        assert!(
            text.contains(&unclear.replace('\'', "&#39;")),
            "{unclear}: {text}"
        );
    }
    // No English sentence of the pager is left in the Korean render.
    for left in [
        "Question 1 of 2",
        "Next question",
        "Question navigation",
        "Where you stand",
    ] {
        assert!(!korean.contains(left), "{left}: {korean}");
    }
}

/// The model data-processing panel in Korean: the heading, rows, criteria, the
/// version and the change controls are Korean, no English heading is left and
/// no record id is on the page.
#[test]
fn the_data_processing_panel_renders_korean_and_names_no_account() {
    use crate::settings_area::tests::render_data_panel_in;
    let html = render_data_panel_in(Text::new(UiLocale::Ko));
    for text in [
        "모델 데이터 처리",
        "abuse 로그(30일)",
        "학습 사용",
        "하위 처리자",
        "승인 버전 2",
        "이 승인 대체",
        "이 승인 철회",
    ] {
        assert!(html.contains(text), "{text}: {html}");
    }
    assert!(!html.contains("Model data processing"), "{html}");
    let uuid_like = html.as_bytes().windows(36).any(|window| {
        window[8] == b'-'
            && window[13] == b'-'
            && window[18] == b'-'
            && window[23] == b'-'
            && window.iter().all(|b| b.is_ascii_hexdigit() || *b == b'-')
    });
    assert!(!uuid_like, "{html}");
}
