//! Coded refusal of a topic read. The server function answers every refusal
//! (nonexistent, inaccessible or unresolvable id) with the same message, status
//! and `data`; the screen picks its catalog sentences from the decoded code,
//! never from the message text.

use dioxus::prelude::*;
use ideapot_wire::MessageCodeWire;

use crate::controls::{ActionControl, ActionKind};
use crate::i18n::{use_text, Msg};

/// A refusal with `code`: status and `message` stay what they were, the code
/// travels in the error payload `data`.
#[cfg(feature = "server")]
pub(crate) fn refused(message: impl Into<String>, code: MessageCodeWire) -> ServerFnError {
    ServerFnError::ServerError {
        message: message.into(),
        code: 500,
        details: Some(ideapot_wire::refusal_details(code)),
    }
}

/// What a refusal tells the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    TopicUnavailable,
    /// A code this build does not know (or another schema version): the
    /// protected content is still removed, with a generic sentence.
    Unrecognized,
}

/// `Some` when the topic read was refused. A 401 from the auth layer is a
/// refusal without a code; a coded refusal is decided by its code only; any
/// other error (including a bare `"not found"` message) is a transient failure.
pub(crate) fn topic_read_refusal(error: &ServerFnError) -> Option<Refusal> {
    match error {
        ServerFnError::ServerError { code: 401, .. } => Some(Refusal::TopicUnavailable),
        ServerFnError::ServerError {
            details: Some(details),
            ..
        } => Some(match ideapot_wire::refusal_code(details) {
            Some(MessageCodeWire::TopicUnavailable) => Refusal::TopicUnavailable,
            None => Refusal::Unrecognized,
        }),
        _ => None,
    }
}

/// The topic screen when the read failed: a refusal (no retry) or a transient
/// failure (retry).
#[component]
pub(crate) fn TopicReadProblem(refusal: Option<Refusal>, onretry: EventHandler<()>) -> Element {
    let t = use_text();
    rsx! {
        main { class: "screen",
            div { class: "screen-column",
                crate::context_header::StandInHeading { "{t.get(Msg::TopicUnavailableHeading)}" }
                match refusal {
                    Some(Refusal::Unrecognized) => rsx! {
                        p { "{t.get(Msg::RefusalGeneric)}" }
                    },
                    Some(Refusal::TopicUnavailable) => rsx! {
                        p { "{t.get(Msg::TopicUnavailableBody)}" }
                        p { "{t.get(Msg::TopicAccessHint)}" }
                    },
                    None => rsx! {
                        p { "{t.get(Msg::TopicUnavailableBody)}" }
                        p { "{t.get(Msg::TopicAccessHint)}" }
                        div { class: "action-row",
                            ActionControl {
                                id: "topic-refresh-retry",
                                label: t.get(Msg::TopicRefreshRetry).into_owned(),
                                kind: ActionKind::Secondary,
                                onclick: move |_| onretry.call(()),
                            }
                        }
                    },
                }
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;

    fn coded(message: &str, code: MessageCodeWire) -> ServerFnError {
        ServerFnError::ServerError {
            message: message.into(),
            code: 500,
            details: Some(ideapot_wire::refusal_details(code)),
        }
    }

    #[test]
    fn a_coded_refusal_is_a_refusal_whatever_the_message_says() {
        for message in [
            "not found",
            "unauthenticated",
            "request denied",
            "anything else",
        ] {
            assert_eq!(
                topic_read_refusal(&coded(message, MessageCodeWire::TopicUnavailable)),
                Some(Refusal::TopicUnavailable),
                "{message}"
            );
        }
    }

    #[test]
    fn refused_builds_the_coded_error_with_the_unchanged_message_and_status() {
        let error = refused("not found", MessageCodeWire::TopicUnavailable);
        assert_eq!(error, coded("not found", MessageCodeWire::TopicUnavailable));
        assert_eq!(topic_read_refusal(&error), Some(Refusal::TopicUnavailable));
    }

    #[test]
    fn a_bare_message_is_not_a_refusal() {
        for message in ["not found", "unauthenticated", "request denied"] {
            assert_eq!(topic_read_refusal(&ServerFnError::new(message)), None);
        }
    }

    #[test]
    fn a_401_status_from_the_auth_middleware_is_a_refusal() {
        let error = ServerFnError::ServerError {
            message: "session expired elsewhere".into(),
            code: 401,
            details: None,
        };
        assert_eq!(topic_read_refusal(&error), Some(Refusal::TopicUnavailable));
    }

    #[test]
    fn transient_failures_are_not_refusals() {
        for error in [
            ServerFnError::new("topic access unavailable"),
            ServerFnError::new("session unavailable"),
            ServerFnError::new("request failed"),
            ServerFnError::new("reflection pending"),
            ServerFnError::Deserialization("not found".into()),
            ServerFnError::Response("request denied".into()),
        ] {
            assert_eq!(topic_read_refusal(&error), None, "{error}");
        }
    }

    #[test]
    fn an_undecodable_code_is_an_unrecognized_refusal() {
        for raw in [
            r#"{"schema_version":1,"code":"SomethingNew"}"#,
            r#"{"schema_version":2,"code":"TopicUnavailable"}"#,
            r#"{"unrelated":true}"#,
        ] {
            let error = ServerFnError::ServerError {
                message: "not found".into(),
                code: 500,
                details: Some(serde_json::from_str(raw).expect("json")),
            };
            assert_eq!(
                topic_read_refusal(&error),
                Some(Refusal::Unrecognized),
                "{raw}"
            );
        }
    }
}
