//! The document title follows the route: sign-in, the topic list and the
//! not-found screen have their own titles; a topic area is titled with its area
//! and the topic's title when the shell may name the topic (the list read the
//! signed-in person is allowed to see), and every other route, including a
//! refused or missing topic, shows the product name. Rendered by the shell
//! frame, so a route change replaces the title instead of leaving the previous
//! one in place and a lost permission takes the topic's title away with it.

use dioxus::prelude::*;

use crate::i18n::{use_text, Msg, Text};
use crate::routes::Route;
use crate::workspace_nav::Area;

fn title_for(route: &Route, topic: Option<&str>, t: Text) -> Msg {
    match (route, topic) {
        (Route::Login {}, _) => Msg::PageTitleSignIn,
        (Route::Home {}, _) => Msg::PageTitleTopics,
        (Route::NotFound { .. }, _) => Msg::PageTitleNotFound,
        (route, Some(topic)) => match Area::of(route) {
            Some(area) => Msg::PageTitleArea {
                area: t.get(area.label()).into_owned(),
                topic: topic.to_owned(),
            },
            None => Msg::ProductName,
        },
        _ => Msg::ProductName,
    }
}

#[component]
pub(crate) fn PageTitle(route: Route, topic: Option<String>) -> Element {
    let t = use_text();
    let text = t.get(title_for(&route, topic.as_deref(), t));
    rsx! {
        document::Title { "{text}" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::UiLocale;

    fn title(route: &Route, topic: Option<&str>, locale: UiLocale) -> String {
        let t = Text::new(locale);
        t.get(title_for(route, topic, t)).into_owned()
    }

    #[test]
    fn title_follows_the_route_and_locale() {
        let routes = [
            (Route::Login {}, "Sign in · IdeaPot", "로그인 · IdeaPot"),
            (Route::Home {}, "Topics · IdeaPot", "사안 · IdeaPot"),
            (Route::Topic { id: "x".into() }, "IdeaPot", "IdeaPot"),
            (
                Route::NotFound {
                    segments: vec!["nope".into()],
                },
                "Page not found · IdeaPot",
                "페이지를 찾을 수 없음 · IdeaPot",
            ),
        ];
        for (route, english, korean) in routes {
            assert_eq!(title(&route, None, UiLocale::En), english);
            assert_eq!(title(&route, None, UiLocale::Ko), korean);
        }
    }

    #[test]
    fn an_accessible_topic_area_is_titled_with_its_area_and_the_topic() {
        let id = "t".to_owned();
        let areas = [
            (Route::Topic { id: id.clone() }, "Overview", "개요"),
            (
                Route::Evidence {
                    topic_id: id.clone(),
                },
                "Evidence and claims",
                "근거와 주장",
            ),
            (
                Route::Understanding {
                    topic_id: id.clone(),
                },
                "Understanding and stance",
                "이해와 입장",
            ),
            (
                Route::Decision {
                    topic_id: id.clone(),
                },
                "Decision",
                "결정",
            ),
            (
                Route::ImpactReview {
                    topic_id: id.clone(),
                },
                "Impact",
                "영향",
            ),
            (
                Route::Artifacts {
                    topic_id: id.clone(),
                },
                "Artifacts",
                "산출물",
            ),
            (
                Route::Handoff {
                    topic_id: id.clone(),
                },
                "Artifacts",
                "산출물",
            ),
            (
                Route::Concepts {
                    topic_id: id.clone(),
                },
                "Concepts",
                "개념",
            ),
            (
                Route::ClientRelay {
                    topic_id: id.clone(),
                },
                "Client relay",
                "고객 중계",
            ),
            (
                Route::SharingSettings {
                    topic_id: id.clone(),
                },
                "Sharing settings",
                "공유 설정",
            ),
        ];
        for (route, english, korean) in areas {
            assert_eq!(
                title(&route, Some("Pilot"), UiLocale::En),
                format!("{english} · Pilot · IdeaPot")
            );
            assert_eq!(
                title(&route, Some("Pilot"), UiLocale::Ko),
                format!("{korean} · Pilot · IdeaPot")
            );
            // Without the topic's title (refused, missing, still loading) the
            // title is the product name, whatever the area.
            assert_eq!(title(&route, None, UiLocale::En), "IdeaPot");
            assert_eq!(title(&route, None, UiLocale::Ko), "IdeaPot");
        }
    }

    #[test]
    fn a_topic_title_never_reaches_a_route_without_an_area() {
        for route in [Route::Home {}, Route::Login {}] {
            assert!(!title(&route, Some("Pilot"), UiLocale::En).contains("Pilot"));
        }
    }
}
