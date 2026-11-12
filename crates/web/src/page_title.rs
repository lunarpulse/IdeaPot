//! The document title follows the route: sign-in and the topic list have their
//! own titles, every other route (including a refused topic) shows the product
//! name. Rendered by `AppLayout`, so a route change replaces the title instead
//! of leaving the previous one in place.

use dioxus::prelude::*;

use crate::i18n::{use_text, Msg};
use crate::routes::Route;

fn title_for(route: &Route) -> Msg {
    match route {
        Route::Login {} => Msg::PageTitleSignIn,
        Route::Home {} => Msg::PageTitleTopics,
        _ => Msg::ProductName,
    }
}

#[component]
pub(crate) fn PageTitle(route: Route) -> Element {
    let text = use_text().get(title_for(&route));
    rsx! {
        document::Title { "{text}" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Text, UiLocale};

    #[test]
    fn title_follows_the_route_and_locale() {
        let routes = [
            (Route::Login {}, "Sign in · IdeaPot", "로그인 · IdeaPot"),
            (Route::Home {}, "Topics · IdeaPot", "사안 · IdeaPot"),
            (Route::Topic { id: "x".into() }, "IdeaPot", "IdeaPot"),
            (Route::Session { id: "x".into() }, "IdeaPot", "IdeaPot"),
        ];
        for (route, english, korean) in routes {
            assert_eq!(Text::new(UiLocale::En).get(title_for(&route)), english);
            assert_eq!(Text::new(UiLocale::Ko).get(title_for(&route)), korean);
        }
    }
}
