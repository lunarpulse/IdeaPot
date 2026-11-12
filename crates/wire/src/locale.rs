//! Display-language vocabulary shared by the server (cookie, `<html lang>`) and
//! the web render. The locale selects UI text only; it never reaches commands,
//! authorization, content or context versions.

use serde::{Deserialize, Serialize};

/// Cookie that carries the chosen display language.
pub const LOCALE_COOKIE: &str = "ip_locale";
/// Form endpoint that changes the display language.
pub const LOCALE_PATH: &str = "/api/locale";

/// Supported display languages. English is the default and the closed fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiLocale {
    #[default]
    En,
    Ko,
}

impl UiLocale {
    /// Only `"ko"` selects Korean; every other value (including unknown) is English.
    pub fn parse(value: &str) -> Self {
        if value == "ko" {
            Self::Ko
        } else {
            Self::En
        }
    }

    /// BCP 47 language tag used for the cookie value and `<html lang>`.
    pub fn tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ko => "ko",
        }
    }

    /// The locale of the `ip_locale` cookie among the values of every `Cookie`
    /// header field (a client may send several fields): the first occurrence in
    /// field order wins; absent or unknown is English. The server's `<html lang>`
    /// and the web render both read the cookie only through this function.
    pub fn from_cookie_fields<'a>(fields: impl IntoIterator<Item = &'a str>) -> Self {
        fields
            .into_iter()
            .flat_map(|field| field.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .find_map(|(name, value)| (name == LOCALE_COOKIE).then_some(value))
            .map_or_else(Self::default, Self::parse)
    }
}

/// Form body of `POST /api/locale`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocaleChoiceWire {
    pub locale: String,
    pub return_to: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ko_selects_korean() {
        assert_eq!(UiLocale::parse("ko"), UiLocale::Ko);
        for other in ["en", "", "xx", "KO", "ko ", "fr"] {
            assert_eq!(UiLocale::parse(other), UiLocale::En, "{other:?}");
        }
        assert_eq!(UiLocale::default(), UiLocale::En);
    }

    #[test]
    fn tags_round_trip_through_parse() {
        for locale in [UiLocale::En, UiLocale::Ko] {
            assert_eq!(UiLocale::parse(locale.tag()), locale);
        }
    }

    #[test]
    fn the_cookie_is_read_from_every_header_field_first_match_wins() {
        assert_eq!(UiLocale::from_cookie_fields([]), UiLocale::En);
        assert_eq!(
            UiLocale::from_cookie_fields(["a=b; ip_locale=ko"]),
            UiLocale::Ko
        );
        // Separate fields, the locale in a later one.
        assert_eq!(
            UiLocale::from_cookie_fields(["ip_session=abc", "ip_locale=ko"]),
            UiLocale::Ko
        );
        // The first occurrence wins, also across fields.
        assert_eq!(
            UiLocale::from_cookie_fields(["ip_locale=en", "ip_locale=ko"]),
            UiLocale::En
        );
        assert_eq!(
            UiLocale::from_cookie_fields(["x_ip_locale=ko"]),
            UiLocale::En
        );
        assert_eq!(UiLocale::from_cookie_fields(["ip_locale=xx"]), UiLocale::En);
    }
}
