//! UI text catalog. Every sentence a migrated module shows is a [`Msg`]; each
//! locale file maps every `Msg` with a wildcard-free `match`, so a key without
//! a Korean value does not compile. The locale only selects text: it never
//! reaches server functions, DTO content, authorization or context versions.

use std::borrow::Cow;

use dioxus::prelude::*;
pub(crate) use ideapot_wire::UiLocale;

mod en;
mod ko;

/// One catalog sentence. Names follow `<area><element><role>`; arguments are
/// typed values (numbers, user content, sentences the server composed) and are
/// never translated here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Msg {
    ProductName,
    PageTitleSignIn,
    PageTitleTopics,
    SignInHeading,
    SignInInvalid,
    AccountHandleLabel,
    PasswordLabel,
    SignInAction,
    HomeHeading,
    SkipToContent,
    OpenTopicAction,
    OpenTopicDescription,
    TopicTitleLabel,
    TopicPurposeLabel,
    OpenTopicSubmit,
    OpenTopicClose,
    OpenTopicWorking,
    OpenTopicUnknown,
    OpenTopicRejected(String),
    YourTopicsHeading,
    TopicsEmpty,
    TopicsLoadFailed,
    TopicsLoading,
    TopicVersion(u64),
    TopicUnavailableHeading,
    TopicUnavailableBody,
    TopicAccessHint,
    TopicRefreshRetry,
    RefusalGeneric,
    LocaleCurrent,
    LocaleSwitchAction,
    AttentionCategoryExpertRequests,
    AttentionCategoryChanges,
    AttentionCategoryDissent,
    AttentionImportanceHigh,
    AttentionImportanceNormal,
    AttentionDeliveryImmediate,
    AttentionDeliveryDaily,
    AttentionSettings {
        expert_requests: String,
        changes: String,
    },
    AttentionSummary {
        day: String,
        category: String,
        count: u32,
    },
    AttentionPremise {
        state: String,
        previous: Option<String>,
        condition: Option<String>,
    },
    AttentionConditions(String),
    AttentionNewForYou {
        category: String,
        reason: String,
    },
    AttentionHeading,
    AttentionIntro,
    AttentionLoadFailed,
    AttentionRetry,
    AttentionChangeHint,
    AttentionNotificationSettingsLink,
    AttentionDailySummariesLabel,
    AttentionNothing,
    AttentionItemsLabel,
    AttentionMarkAll,
    AttentionLoading,
    AttentionMarked,
    AttentionMarkFailed,
    AttentionTopic(String),
    AttentionReason(String),
    AttentionImpact(String),
    AttentionAction(String),
    AttentionSince(String),
    AttentionRead,
    AttentionUnread,
    AttentionMarkRead,
    NavLabel,
    NavWorkspaceGroup,
    NavHome,
    NavCurrentLocation,
    NavCurrentTopicGroup,
    NavMainFlow,
    NavOtherAreas,
    AreaOverview,
    AreaEvidence,
    AreaUnderstanding,
    AreaDecision,
    AreaImpact,
    AreaArtifacts,
    AreaConcepts,
    AreaClientRelay,
    AreaSharingSettings,
    IdentitySignedInAs(String),
    IdentitySignedIn,
    SignOutAction,
    NavOpen,
    PageTitleArea {
        area: String,
        topic: String,
    },
    PageTitleNotFound,
    NotFoundHeading,
    NotFoundBody,
    GoHome,
    ShellErrorHeading,
    ShellErrorBody,
    ShellErrorRetry,
    ViewRefreshed,
}

impl Msg {
    /// One value per variant (arguments empty). Tests walk it; `example_index`
    /// has no wildcard arm, so a new variant must be given an index here.
    #[cfg(test)]
    pub(crate) const EXAMPLES: &'static [Msg] = &[
        Msg::ProductName,
        Msg::PageTitleSignIn,
        Msg::PageTitleTopics,
        Msg::SignInHeading,
        Msg::SignInInvalid,
        Msg::AccountHandleLabel,
        Msg::PasswordLabel,
        Msg::SignInAction,
        Msg::HomeHeading,
        Msg::SkipToContent,
        Msg::OpenTopicAction,
        Msg::OpenTopicDescription,
        Msg::TopicTitleLabel,
        Msg::TopicPurposeLabel,
        Msg::OpenTopicSubmit,
        Msg::OpenTopicClose,
        Msg::OpenTopicWorking,
        Msg::OpenTopicUnknown,
        Msg::OpenTopicRejected(String::new()),
        Msg::YourTopicsHeading,
        Msg::TopicsEmpty,
        Msg::TopicsLoadFailed,
        Msg::TopicsLoading,
        Msg::TopicVersion(0),
        Msg::TopicUnavailableHeading,
        Msg::TopicUnavailableBody,
        Msg::TopicAccessHint,
        Msg::TopicRefreshRetry,
        Msg::RefusalGeneric,
        Msg::LocaleCurrent,
        Msg::LocaleSwitchAction,
        Msg::AttentionCategoryExpertRequests,
        Msg::AttentionCategoryChanges,
        Msg::AttentionCategoryDissent,
        Msg::AttentionImportanceHigh,
        Msg::AttentionImportanceNormal,
        Msg::AttentionDeliveryImmediate,
        Msg::AttentionDeliveryDaily,
        Msg::AttentionSettings {
            expert_requests: String::new(),
            changes: String::new(),
        },
        Msg::AttentionSummary {
            day: String::new(),
            category: String::new(),
            count: 0,
        },
        Msg::AttentionPremise {
            state: String::new(),
            previous: None,
            condition: None,
        },
        Msg::AttentionConditions(String::new()),
        Msg::AttentionNewForYou {
            category: String::new(),
            reason: String::new(),
        },
        Msg::AttentionHeading,
        Msg::AttentionIntro,
        Msg::AttentionLoadFailed,
        Msg::AttentionRetry,
        Msg::AttentionChangeHint,
        Msg::AttentionNotificationSettingsLink,
        Msg::AttentionDailySummariesLabel,
        Msg::AttentionNothing,
        Msg::AttentionItemsLabel,
        Msg::AttentionMarkAll,
        Msg::AttentionLoading,
        Msg::AttentionMarked,
        Msg::AttentionMarkFailed,
        Msg::AttentionTopic(String::new()),
        Msg::AttentionReason(String::new()),
        Msg::AttentionImpact(String::new()),
        Msg::AttentionAction(String::new()),
        Msg::AttentionSince(String::new()),
        Msg::AttentionRead,
        Msg::AttentionUnread,
        Msg::AttentionMarkRead,
        Msg::NavLabel,
        Msg::NavWorkspaceGroup,
        Msg::NavHome,
        Msg::NavCurrentLocation,
        Msg::NavCurrentTopicGroup,
        Msg::NavMainFlow,
        Msg::NavOtherAreas,
        Msg::AreaOverview,
        Msg::AreaEvidence,
        Msg::AreaUnderstanding,
        Msg::AreaDecision,
        Msg::AreaImpact,
        Msg::AreaArtifacts,
        Msg::AreaConcepts,
        Msg::AreaClientRelay,
        Msg::AreaSharingSettings,
        Msg::IdentitySignedInAs(String::new()),
        Msg::IdentitySignedIn,
        Msg::SignOutAction,
        Msg::NavOpen,
        Msg::PageTitleArea {
            area: String::new(),
            topic: String::new(),
        },
        Msg::PageTitleNotFound,
        Msg::NotFoundHeading,
        Msg::NotFoundBody,
        Msg::GoHome,
        Msg::ShellErrorHeading,
        Msg::ShellErrorBody,
        Msg::ShellErrorRetry,
        Msg::ViewRefreshed,
    ];
}

/// The locale's catalog. `Copy`, so event handlers and async blocks take it by value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Text(UiLocale);

impl Text {
    pub(crate) fn new(locale: UiLocale) -> Self {
        Self(locale)
    }

    pub(crate) fn locale(self) -> UiLocale {
        self.0
    }

    pub(crate) fn get(self, msg: Msg) -> Cow<'static, str> {
        match self.0 {
            UiLocale::En => en::text(msg),
            UiLocale::Ko => ko::text(msg),
        }
    }
}

/// The request's locale; English when no provider is mounted.
pub(crate) fn use_locale() -> UiLocale {
    try_use_context::<UiLocale>().unwrap_or_default()
}

pub(crate) fn use_text() -> Text {
    Text::new(use_locale())
}

/// The locale cookie of the current server request; English outside a request.
/// Only `App` calls this, inside `use_server_cached`, so SSR and the client
/// share one value.
#[cfg(feature = "server")]
pub(crate) fn request_locale() -> UiLocale {
    let Some(context) = dioxus::fullstack::FullstackContext::current() else {
        return UiLocale::default();
    };
    let parts = context.parts_mut();
    UiLocale::from_cookie_fields(
        parts
            .headers
            .get_all("cookie")
            .iter()
            .filter_map(|value| value.to_str().ok()),
    )
}

/// Outside the server build there is no request to read; the client gets the
/// server's value through `use_server_cached`, and tests mount a provider.
#[cfg(not(feature = "server"))]
pub(crate) fn request_locale() -> UiLocale {
    UiLocale::default()
}

#[cfg(test)]
fn example_index(msg: &Msg) -> usize {
    match msg {
        Msg::ProductName => 0,
        Msg::PageTitleSignIn => 1,
        Msg::PageTitleTopics => 2,
        Msg::SignInHeading => 3,
        Msg::SignInInvalid => 4,
        Msg::AccountHandleLabel => 5,
        Msg::PasswordLabel => 6,
        Msg::SignInAction => 7,
        Msg::HomeHeading => 8,
        Msg::SkipToContent => 9,
        Msg::OpenTopicAction => 10,
        Msg::OpenTopicDescription => 11,
        Msg::TopicTitleLabel => 12,
        Msg::TopicPurposeLabel => 13,
        Msg::OpenTopicSubmit => 14,
        Msg::OpenTopicClose => 15,
        Msg::OpenTopicWorking => 16,
        Msg::OpenTopicUnknown => 17,
        Msg::OpenTopicRejected(_) => 18,
        Msg::YourTopicsHeading => 19,
        Msg::TopicsEmpty => 20,
        Msg::TopicsLoadFailed => 21,
        Msg::TopicsLoading => 22,
        Msg::TopicVersion(_) => 23,
        Msg::TopicUnavailableHeading => 24,
        Msg::TopicUnavailableBody => 25,
        Msg::TopicAccessHint => 26,
        Msg::TopicRefreshRetry => 27,
        Msg::RefusalGeneric => 28,
        Msg::LocaleCurrent => 29,
        Msg::LocaleSwitchAction => 30,
        Msg::AttentionCategoryExpertRequests => 31,
        Msg::AttentionCategoryChanges => 32,
        Msg::AttentionCategoryDissent => 33,
        Msg::AttentionImportanceHigh => 34,
        Msg::AttentionImportanceNormal => 35,
        Msg::AttentionDeliveryImmediate => 36,
        Msg::AttentionDeliveryDaily => 37,
        Msg::AttentionSettings { .. } => 38,
        Msg::AttentionSummary { .. } => 39,
        Msg::AttentionPremise { .. } => 40,
        Msg::AttentionConditions(_) => 41,
        Msg::AttentionNewForYou { .. } => 42,
        Msg::AttentionHeading => 43,
        Msg::AttentionIntro => 44,
        Msg::AttentionLoadFailed => 45,
        Msg::AttentionRetry => 46,
        Msg::AttentionChangeHint => 47,
        Msg::AttentionNotificationSettingsLink => 48,
        Msg::AttentionDailySummariesLabel => 49,
        Msg::AttentionNothing => 50,
        Msg::AttentionItemsLabel => 51,
        Msg::AttentionMarkAll => 52,
        Msg::AttentionLoading => 53,
        Msg::AttentionMarked => 54,
        Msg::AttentionMarkFailed => 55,
        Msg::AttentionTopic(_) => 56,
        Msg::AttentionReason(_) => 57,
        Msg::AttentionImpact(_) => 58,
        Msg::AttentionAction(_) => 59,
        Msg::AttentionSince(_) => 60,
        Msg::AttentionRead => 61,
        Msg::AttentionUnread => 62,
        Msg::AttentionMarkRead => 63,
        Msg::NavLabel => 64,
        Msg::NavWorkspaceGroup => 65,
        Msg::NavHome => 66,
        Msg::NavCurrentLocation => 67,
        Msg::NavCurrentTopicGroup => 68,
        Msg::NavMainFlow => 69,
        Msg::NavOtherAreas => 70,
        Msg::AreaOverview => 71,
        Msg::AreaEvidence => 72,
        Msg::AreaUnderstanding => 73,
        Msg::AreaDecision => 74,
        Msg::AreaImpact => 75,
        Msg::AreaArtifacts => 76,
        Msg::AreaConcepts => 77,
        Msg::AreaClientRelay => 78,
        Msg::AreaSharingSettings => 79,
        Msg::IdentitySignedInAs(_) => 80,
        Msg::IdentitySignedIn => 81,
        Msg::SignOutAction => 82,
        Msg::NavOpen => 83,
        Msg::PageTitleArea { .. } => 84,
        Msg::PageTitleNotFound => 85,
        Msg::NotFoundHeading => 86,
        Msg::NotFoundBody => 87,
        Msg::GoHome => 88,
        Msg::ShellErrorHeading => 89,
        Msg::ShellErrorBody => 90,
        Msg::ShellErrorRetry => 91,
        Msg::ViewRefreshed => 92,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values that are the same in both locales on purpose: the product name
    /// and the switch label, which names the target language.
    fn same_in_both(msg: &Msg) -> bool {
        // `PageTitleArea` is two arguments and the product name: no wording of
        // its own, so both locales compose it the same way.
        matches!(
            msg,
            Msg::ProductName | Msg::LocaleSwitchAction | Msg::PageTitleArea { .. }
        )
    }

    fn has_hangul(text: &str) -> bool {
        text.chars().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c))
    }

    fn surface_code(text: &str) -> bool {
        let bytes = text.as_bytes();
        bytes.windows(4).enumerate().any(|(start, window)| {
            window[0] == b'S'
                && window[1] == b'-'
                && window[2].is_ascii_digit()
                && window[3].is_ascii_digit()
                && (start == 0 || !bytes[start - 1].is_ascii_alphanumeric())
        })
    }

    #[test]
    fn examples_cover_every_variant_exactly_once() {
        let mut indexes: Vec<usize> = Msg::EXAMPLES.iter().map(example_index).collect();
        indexes.sort_unstable();
        let expected: Vec<usize> = (0..Msg::EXAMPLES.len()).collect();
        assert_eq!(indexes, expected);
        for (position, msg) in Msg::EXAMPLES.iter().enumerate() {
            assert_eq!(example_index(msg), position, "examples follow index order");
        }
    }

    #[test]
    fn english_has_no_hangul_and_korean_is_translated() {
        let en = Text::new(UiLocale::En);
        let ko = Text::new(UiLocale::Ko);
        for msg in Msg::EXAMPLES {
            let english = en.get(msg.clone());
            let korean = ko.get(msg.clone());
            assert!(!english.is_empty(), "{msg:?}");
            if !same_in_both(msg) {
                assert!(!has_hangul(&english), "{msg:?}: {english}");
            }
            if same_in_both(msg) {
                continue;
            }
            assert!(has_hangul(&korean), "{msg:?}: {korean}");
            assert_ne!(english, korean, "{msg:?}");
        }
    }

    #[test]
    fn no_value_names_a_surface_code() {
        for locale in [UiLocale::En, UiLocale::Ko] {
            let text = Text::new(locale);
            for msg in Msg::EXAMPLES {
                let value = text.get(msg.clone());
                assert!(!surface_code(&value), "{msg:?}: {value}");
            }
        }
        assert!(surface_code("see S-01 now"));
        assert!(!surface_code("PS-01"));
    }

    #[test]
    fn arguments_are_inserted_verbatim() {
        let en = Text::new(UiLocale::En);
        let ko = Text::new(UiLocale::Ko);
        assert_eq!(en.get(Msg::TopicVersion(7)), "Version 7");
        assert!(ko.get(Msg::TopicVersion(7)).contains('7'));
        assert_eq!(
            en.get(Msg::OpenTopicRejected("title is empty".into())),
            "The topic was not opened: title is empty"
        );
        assert!(ko
            .get(Msg::OpenTopicRejected("title is empty".into()))
            .contains("title is empty"));
    }

    #[test]
    fn unknown_locale_values_close_to_english() {
        assert_eq!(UiLocale::parse("xx"), UiLocale::En);
        assert_eq!(
            Text::new(UiLocale::parse("xx")).get(Msg::HomeHeading),
            "Topics"
        );
    }

    /// Hand-copied from `git show HEAD:crates/web/src/{routes,attention}.rs`
    /// as of the commit before the catalog (never derived from the catalog).
    #[test]
    fn english_equals_the_pre_migration_literals() {
        let en = Text::new(UiLocale::En);
        let fixed: &[(Msg, &str)] = &[
            (Msg::PageTitleSignIn, "Sign in · IdeaPot"),
            (Msg::SignInHeading, "Sign in to IdeaPot"),
            (Msg::SignInInvalid, "Invalid account handle or password. Please try again."),
            (Msg::AccountHandleLabel, "Account handle"),
            (Msg::PasswordLabel, "Password"),
            (Msg::SignInAction, "Sign in"),
            (Msg::HomeHeading, "Topics"),
            (Msg::TopicTitleLabel, "Title"),
            (Msg::TopicPurposeLabel, "Purpose"),
            (Msg::OpenTopicSubmit, "Open topic"),
            (Msg::YourTopicsHeading, "Your topics"),
            (Msg::TopicsEmpty, "No topics yet. Open one to get started."),
            (Msg::TopicsLoadFailed, "Topics could not be loaded."),
            (Msg::TopicsLoading, "Loading topics…"),
            (Msg::TopicUnavailableHeading, "Topic unavailable"),
            (Msg::TopicUnavailableBody, "This topic could not be loaded."),
            (Msg::TopicAccessHint, "If you believe you should have access, ask a workspace admin."),
            (Msg::TopicRefreshRetry, "Retry topic refresh"),
            (Msg::AttentionCategoryExpertRequests, "Expert requests"),
            (Msg::AttentionCategoryChanges, "Changes that affect you"),
            (Msg::AttentionCategoryDissent, "Dissent and conditional premises"),
            (Msg::AttentionImportanceHigh, "Important"),
            (Msg::AttentionImportanceNormal, "Normal"),
            (Msg::AttentionDeliveryImmediate, "Immediately"),
            (Msg::AttentionDeliveryDaily, "Once a day"),
            (Msg::AttentionHeading, "Needs your attention"),
            (
                Msg::AttentionIntro,
                "Only you can see this list. It shows what you can act on now. Marking an item as read does not remove it, and nothing here records understanding, stance or agreement.",
            ),
            (Msg::AttentionLoadFailed, "Attention items could not be loaded."),
            (Msg::AttentionRetry, "Retry attention items"),
            (Msg::AttentionChangeHint, "Change them under Sharing settings in any of your topics."),
            (Msg::AttentionNotificationSettingsLink, "Notification settings"),
            (Msg::AttentionDailySummariesLabel, "Daily summaries"),
            (Msg::AttentionNothing, "Nothing needs your attention right now."),
            (Msg::AttentionItemsLabel, "Attention items"),
            (Msg::AttentionMarkAll, "Mark all as read"),
            (Msg::AttentionLoading, "Loading attention items…"),
            (Msg::AttentionMarked, "Marked as read."),
            (Msg::AttentionMarkFailed, "Could not mark as read. Try again."),
            (Msg::AttentionRead, "Read"),
            (Msg::AttentionUnread, "Unread"),
            (Msg::AttentionMarkRead, "Mark as read"),
        ];
        for (msg, literal) in fixed {
            assert_eq!(en.get(msg.clone()), *literal, "{msg:?}");
        }
        // Sentences with arguments, as the old `format!`s composed them.
        assert_eq!(en.get(Msg::TopicVersion(12)), "Version 12");
        assert_eq!(
            en.get(Msg::AttentionSettings {
                expert_requests: "Immediately".into(),
                changes: "Once a day".into(),
            }),
            "Notifications: Expert requests — Immediately · Changes that affect you — Once a day · Dissent and conditional premises — Always immediately"
        );
        assert_eq!(
            en.get(Msg::AttentionSummary {
                day: "2026-11-12".into(),
                category: "Expert requests".into(),
                count: 3,
            }),
            "Daily summary for 2026-11-12 UTC — Expert requests: 3 item(s) from that day still need your attention."
        );
        assert_eq!(
            en.get(Msg::AttentionPremise {
                state: "If premise".into(),
                previous: Some("Fact".into()),
                condition: None,
            }),
            "Premise: If premise (was Fact) · Condition: Unknown"
        );
        assert_eq!(
            en.get(Msg::AttentionPremise {
                state: "If premise".into(),
                previous: None,
                condition: Some("C2-x".into()),
            }),
            "Premise: If premise · Condition: C2-x"
        );
        assert_eq!(
            en.get(Msg::AttentionConditions(String::new())),
            "Conditions: None"
        );
        assert_eq!(
            en.get(Msg::AttentionConditions("Only on Tuesdays".into())),
            "Conditions: Only on Tuesdays"
        );
        assert_eq!(
            en.get(Msg::AttentionNewForYou {
                category: "Changes that affect you".into(),
                reason: "Reason c.".into(),
            }),
            "New for you: Changes that affect you — Reason c."
        );
        assert_eq!(en.get(Msg::AttentionTopic("T".into())), "Topic: T");
        assert_eq!(en.get(Msg::AttentionReason("R".into())), "Reason: R");
        assert_eq!(en.get(Msg::AttentionImpact("I".into())), "Impact: I");
        assert_eq!(en.get(Msg::AttentionAction("A".into())), "Needed action: A");
        assert_eq!(
            en.get(Msg::AttentionSince("2026-11-12 10:00 UTC".into())),
            "Since 2026-11-12 10:00 UTC"
        );
    }
}
