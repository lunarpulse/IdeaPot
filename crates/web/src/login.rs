//! Sign-in screen: a plain form post (works without script), catalog text,
//! the shared controls and the display-language switch.

use dioxus::prelude::*;

use crate::controls::{ActionControl, ActionKind, FeedbackMessage, InputControl, Tone};
use crate::i18n::{use_text, Msg};
use crate::locale_switch::LocaleSwitch;

#[cfg(feature = "web")]
fn login_error_in_url() -> bool {
    web_sys::window()
        .and_then(|window| window.location().search().ok())
        .is_some_and(|search| search.contains("error=invalid"))
}

#[component]
pub fn Login() -> Element {
    #[cfg(feature = "web")]
    let mut login_error = use_signal(|| false);
    #[cfg(not(feature = "web"))]
    let login_error = use_signal(|| false);
    rsx! {
        main {
            class: "screen",
            onmounted: move |_| {
                #[cfg(feature = "web")]
                login_error.set(login_error_in_url());
            },
            LoginBody { failed: login_error() }
        }
    }
}

/// The sign-in content; `failed` shows the invalid-credentials message.
#[component]
pub(crate) fn LoginBody(failed: bool) -> Element {
    let t = use_text();
    rsx! {
        div { class: "screen-column",
            h1 { class: "type-heading", "{t.get(Msg::SignInHeading)}" }
            if failed {
                FeedbackMessage {
                    id: "login-error",
                    tone: Tone::Error,
                    text: t.get(Msg::SignInInvalid).into_owned(),
                }
            }
            form { method: "post", action: "/api/login", class: "stack",
                InputControl {
                    id: "handle",
                    label: t.get(Msg::AccountHandleLabel).into_owned(),
                    name: "handle",
                    required: true,
                    autocomplete: "username",
                }
                InputControl {
                    id: "password",
                    label: t.get(Msg::PasswordLabel).into_owned(),
                    name: "password",
                    input_type: "password",
                    required: true,
                    autocomplete: "current-password",
                }
                div { class: "action-row",
                    ActionControl {
                        id: "sign-in",
                        label: t.get(Msg::SignInAction).into_owned(),
                        kind: ActionKind::Primary,
                        submit: true,
                    }
                }
            }
            LocaleSwitch { return_to: "/login" }
        }
    }
}
