//! The display-language control: one button that switches to the other
//! language. It is a plain form post to `LOCALE_PATH` (works without script;
//! the Origin check protects it), so the language never changes inside a
//! running session — the next response renders in the new language.

use dioxus::prelude::*;
use ideapot_wire::{UiLocale, LOCALE_PATH};

use crate::controls::{ActionControl, ActionKind};
use crate::i18n::{use_text, Msg};

#[component]
pub(crate) fn LocaleSwitch(return_to: String) -> Element {
    let t = use_text();
    let target = match t.locale() {
        UiLocale::En => UiLocale::Ko,
        UiLocale::Ko => UiLocale::En,
    };
    rsx! {
        form { class: "locale-switch", method: "post", action: LOCALE_PATH,
            span { "{t.get(Msg::LocaleCurrent)}" }
            input { r#type: "hidden", name: "locale", value: target.tag() }
            input { r#type: "hidden", name: "return_to", value: "{return_to}" }
            ActionControl {
                id: "locale-switch",
                stays_in_simple: true,
                label: t.get(Msg::LocaleSwitchAction).into_owned(),
                kind: ActionKind::Secondary,
                submit: true,
                lang: target.tag(),
            }
        }
    }
}
