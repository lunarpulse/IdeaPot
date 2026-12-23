//! Coded refusals. A server function answers every refusal with a closed
//! [`MessageCodeWire`] (and its typed arguments) in the error payload `data`;
//! the screen picks its catalog sentence from the decoded code, never from the
//! message text, which is only the code's name and is never read. A code this
//! build does not know shows the generic refusal. A missing and an
//! out-of-scope topic answer with the same code, status and payload.

use dioxus::prelude::*;
use ideapot_wire::{MessageCodeWire, RefusalFieldWire};

use crate::controls::{ActionControl, ActionKind};
use crate::i18n::{use_text, Msg};

/// The JSON payload Dioxus carries as a server error's details.
#[allow(clippy::disallowed_types)]
pub(crate) type ErrorDetails = serde_json::Value;

/// A refusal with `code` (and its arguments): the payload `data` carries the
/// versioned code; the `message` is the code's name, never shown or read.
pub(crate) fn refused(code: MessageCodeWire) -> ServerFnError {
    ServerFnError::ServerError {
        message: ideapot_wire::refusal_token(code),
        code: 500,
        details: Some(ideapot_wire::refusal_details(code)),
    }
}

/// The error payload a layer in front of a server function writes as a body:
/// the server error the browser would have decoded, carried over unread (the
/// message stays the code's name, the code and details are what screens
/// read). `None` when the body is not one.
pub(crate) fn from_error_body(body: &[u8]) -> Option<ServerFnError> {
    #[derive(serde::Deserialize)]
    struct Body {
        message: String,
        code: u16,
        #[serde(default)]
        details: Option<ErrorDetails>,
    }
    let Body {
        message,
        code,
        details,
    } = serde_json::from_slice(body).ok()?;
    Some(ServerFnError::ServerError {
        message,
        code,
        details,
    })
}

/// The server's refusal of a target the member may not know, whatever the
/// reason (missing, out of scope, an id that does not parse).
#[cfg(feature = "server")]
pub(crate) fn not_found() -> ServerFnError {
    refused(MessageCodeWire::NotFound)
}

/// A service or session the server cannot reach: the outcome is unknown.
#[cfg(feature = "server")]
pub(crate) fn unavailable() -> ServerFnError {
    refused(MessageCodeWire::Unavailable)
}

#[cfg(feature = "server")]
pub(crate) fn unauthenticated() -> ServerFnError {
    refused(MessageCodeWire::Unauthenticated)
}

#[cfg(feature = "server")]
pub(crate) fn invalid_request() -> ServerFnError {
    refused(MessageCodeWire::InvalidRequest)
}

/// A refusal an application service made, as the code its screen words.
#[cfg(feature = "server")]
pub(crate) trait Refused {
    fn refusal(&self) -> MessageCodeWire;
}

#[cfg(feature = "server")]
impl Refused for ideapot_application::services::workbench::WorkbenchError {
    fn refusal(&self) -> MessageCodeWire {
        use ideapot_application::services::workbench::WorkbenchError as E;
        match self {
            E::NotFound => MessageCodeWire::NotFound,
            E::Conflict => MessageCodeWire::ContextChanged,
            E::Unavailable => MessageCodeWire::Unavailable,
            E::Invalid(code) => *code,
        }
    }
}

#[cfg(feature = "server")]
impl Refused for ideapot_application::services::sharing::SharingError {
    fn refusal(&self) -> MessageCodeWire {
        self.code()
    }
}

#[cfg(feature = "server")]
impl Refused for ideapot_application::AttentionError {
    fn refusal(&self) -> MessageCodeWire {
        self.code()
    }
}

#[cfg(feature = "server")]
impl Refused for ideapot_application::OpenTopicError {
    fn refusal(&self) -> MessageCodeWire {
        match self {
            Self::Unauthenticated => MessageCodeWire::Unauthenticated,
            Self::Conflict => MessageCodeWire::RequestConflict,
            Self::Storage => MessageCodeWire::Unavailable,
        }
    }
}

/// The server function error of a service refusal.
#[cfg(feature = "server")]
pub(crate) fn failed(error: impl Refused) -> ServerFnError {
    refused(error.refusal())
}

/// What a refusal says to the screen: a code this build knows, or none (a code
/// from another build, another schema version, or a payload without one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rejection(Option<MessageCodeWire>);

impl Rejection {
    /// The refusal of a code that is known.
    pub(crate) const fn of(code: MessageCodeWire) -> Self {
        Self(Some(code))
    }

    /// The refusal a decoded refusal body (the payload `data` of a server
    /// function, the body of an HTTP error envelope) carries; unknown when it
    /// holds no code this build decodes.
    pub(crate) fn of_details(details: &ErrorDetails) -> Self {
        Self(ideapot_wire::refusal_code(details))
    }

    /// A refusal whose code this build does not know: the generic sentence.
    pub(crate) const fn unknown() -> Self {
        Self(None)
    }

    pub(crate) const fn code(self) -> Option<MessageCodeWire> {
        self.0
    }

    /// Whether this refusal is exactly `code` (arguments included).
    pub(crate) fn is(self, code: MessageCodeWire) -> bool {
        self.0 == Some(code)
    }

    /// The form input a refusal is tied to, if it names one.
    pub(crate) fn field(self) -> Option<RefusalFieldWire> {
        self.0.and_then(|code| code.field())
    }

    /// The catalog sentence of a charged model call that did not end in a
    /// recorded result; `None` for any other refusal.
    pub(crate) fn model_call_failure(self) -> Option<Msg> {
        match self.0? {
            MessageCodeWire::CallInterrupted => Some(Msg::ModelCallInterrupted),
            MessageCodeWire::CallConflict => Some(Msg::ModelCallConflict),
            MessageCodeWire::CallDenied => Some(Msg::ModelCallDenied),
            MessageCodeWire::CallUnavailable => Some(Msg::ModelCallUnavailable),
            _ => None,
        }
    }

    /// A charged model call that settled without a result: an explicit retry
    /// is new work (an interrupted one keeps its command).
    pub(crate) fn settled_model_failure(self) -> bool {
        matches!(
            self.0,
            Some(
                MessageCodeWire::CallConflict
                    | MessageCodeWire::CallDenied
                    | MessageCodeWire::CallUnavailable
            )
        )
    }
}

impl From<MessageCodeWire> for Rejection {
    fn from(code: MessageCodeWire) -> Self {
        Self::of(code)
    }
}

/// The refusal a failed server call carries. A 401 from the auth layer is
/// `Unauthenticated`; a payload without a code this build decodes is unknown.
pub(crate) fn rejection_of(error: &ServerFnError) -> Rejection {
    match error {
        ServerFnError::ServerError {
            details: Some(details),
            ..
        } => Rejection::of_details(details),
        ServerFnError::ServerError { code: 401, .. } => {
            Rejection::of(MessageCodeWire::Unauthenticated)
        }
        _ => Rejection::unknown(),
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
/// refusal without a code; a coded refusal is decided by its code only (an
/// unknown code is `Unrecognized`); any other error is a transient failure.
pub(crate) fn topic_read_refusal(error: &ServerFnError) -> Option<Refusal> {
    match error {
        ServerFnError::ServerError { code: 401, .. } => Some(Refusal::TopicUnavailable),
        ServerFnError::ServerError {
            details: Some(details),
            ..
        } => match ideapot_wire::refusal_code(details) {
            Some(MessageCodeWire::TopicUnavailable) => Some(Refusal::TopicUnavailable),
            Some(_) => None,
            None => Some(Refusal::Unrecognized),
        },
        _ => None,
    }
}

/// Whether the refusal screen announces itself: only a refusal that replaced
/// the topic the frame showed (`shown`: a live revocation, where the focused
/// control vanishes with the content) is announced, and it stays announced
/// while the refusal is in force, after the frame dropped what it showed.
/// A refusal met on arrival (a direct address, the server's render, a move
/// to a refused topic) is the screen's first content, read as the page
/// itself; an alert there would say it twice.
pub(crate) fn use_refusal_announced(refused: bool, shown: bool) -> bool {
    let mut revoked = use_signal(|| false);
    let announced = refused && (shown || *revoked.peek());
    if *revoked.peek() != announced {
        revoked.set(announced);
    }
    announced
}

/// The topic screen when the read failed: a refusal (no retry) or a transient
/// failure (retry). `announce` makes the heading and its sentences an alert
/// (see [`use_refusal_announced`]).
#[component]
pub(crate) fn TopicReadProblem(
    refusal: Option<Refusal>,
    #[props(default)] announce: bool,
    onretry: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        main { class: "screen",
            div { class: "screen-column",
                div { role: if announce { "alert" },
                    crate::context_header::StandInHeading { "{t.get(Msg::TopicUnavailableHeading)}" }
                    if refusal == Some(Refusal::Unrecognized) {
                        p { "{t.get(Msg::RefusalGeneric)}" }
                    } else {
                        p { "{t.get(Msg::TopicUnavailableBody)}" }
                        p { "{t.get(Msg::TopicAccessHint)}" }
                    }
                }
                if refusal.is_none() {
                    div { class: "action-row",
                        ActionControl {
                            id: "topic-refresh-retry",
                            stays_in_simple: true,
                            label: t.get(Msg::TopicRefreshRetry).into_owned(),
                            kind: ActionKind::Secondary,
                            onclick: move |_| onretry.call(()),
                        }
                    }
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
    fn refused_builds_the_coded_error_named_by_its_code() {
        let error = refused(MessageCodeWire::TopicUnavailable);
        assert_eq!(
            error,
            coded("TopicUnavailable", MessageCodeWire::TopicUnavailable)
        );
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

    /// What the topic frame tells the refusal screen: whether its read is
    /// refused and whether it shows the topic.
    #[derive(Clone, Copy)]
    struct Frame {
        refused: Signal<bool>,
        shown: Signal<bool>,
    }

    /// The topic frame's part in it (`routes::FrameTopic`): the render that
    /// first sees the refusal also drops the topic it showed.
    #[component]
    fn FrameStandIn() -> Element {
        let frame = use_context::<Frame>();
        let refused = (frame.refused)();
        let shown = (frame.shown)();
        let announce = use_refusal_announced(refused, shown);
        if refused && shown {
            let mut dropped = frame.shown;
            dropped.set(false);
        }
        rsx! {
            if refused {
                TopicReadProblem { refusal: Some(Refusal::TopicUnavailable), announce, onretry: |_| {} }
            } else {
                p { "the topic" }
            }
        }
    }

    fn frame_dom(refused: bool, shown: bool) -> (VirtualDom, Frame) {
        let mut dom = VirtualDom::new(FrameStandIn);
        let frame = dom.in_scope(ScopeId::ROOT, || Frame {
            refused: Signal::new(refused),
            shown: Signal::new(shown),
        });
        dom.provide_root_context(frame);
        dom.rebuild_in_place();
        (dom, frame)
    }

    fn rendered(dom: &mut VirtualDom) -> String {
        for _ in 0..4 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        dioxus_ssr::render(dom)
    }

    fn set(dom: &VirtualDom, signal: Signal<bool>, value: bool) {
        dom.in_runtime(|| {
            let mut signal = signal;
            signal.set(value);
        });
    }

    #[test]
    fn a_refusal_that_replaces_the_shown_topic_is_an_alert_until_it_lifts() {
        let (mut dom, frame) = frame_dom(false, true);
        let before = rendered(&mut dom);
        assert!(
            before.contains("the topic") && !before.contains("role=\"alert\""),
            "{before}"
        );
        // Access is revoked while the topic is on screen: the refusal says
        // itself, heading and sentences in the one alert.
        set(&dom, frame.refused, true);
        let revoked = rendered(&mut dom);
        assert!(
            revoked.contains("<div role=\"alert\"><h1")
                && revoked.contains("Topic unavailable</h1><p>This topic could not be loaded.</p>"),
            "{revoked}"
        );
        assert_eq!(revoked.matches("role=\"alert\"").count(), 1, "{revoked}");
        // The frame dropped the topic in that render; the alert stays.
        assert!(dom.in_runtime(|| !*frame.shown.peek()));
        assert!(rendered(&mut dom).contains("<div role=\"alert\">"));
        // The refusal lifts and the topic shows again; a second revocation
        // is announced again.
        set(&dom, frame.refused, false);
        set(&dom, frame.shown, true);
        let lifted = rendered(&mut dom);
        assert!(
            lifted.contains("the topic") && !lifted.contains("role=\"alert\""),
            "{lifted}"
        );
        set(&dom, frame.refused, true);
        assert!(rendered(&mut dom).contains("<div role=\"alert\">"));
    }

    #[test]
    fn a_refusal_met_on_arrival_is_no_alert() {
        // A direct address (and the server's render): the refusal is the
        // frame's first content, never an alert, however often it renders.
        let (mut dom, _frame) = frame_dom(true, false);
        let html = rendered(&mut dom);
        assert!(html.contains("Topic unavailable"), "{html}");
        assert!(!html.contains("role=\"alert\""), "{html}");
        assert!(!rendered(&mut dom).contains("role"));
    }
}

#[cfg(test)]
mod catalog_tests {
    use super::*;
    use crate::i18n::Text;
    use ideapot_wire::UiLocale;

    #[test]
    fn every_refusal_code_is_worded_in_both_locales() {
        let (en, ko) = (Text::new(UiLocale::En), Text::new(UiLocale::Ko));
        for code in MessageCodeWire::SAMPLES {
            let msg = Msg::Refused(Rejection::of(*code));
            let (english, korean) = (en.get(msg.clone()), ko.get(msg));
            assert!(
                !english.trim().is_empty(),
                "{code:?} has no English sentence"
            );
            assert!(!korean.trim().is_empty(), "{code:?} has no Korean sentence");
            assert_ne!(english, korean, "{code:?} is not translated");
        }
    }

    #[test]
    fn a_code_this_build_does_not_know_says_the_generic_refusal() {
        for details in [
            serde_json::json!({"schema_version": 1, "code": "SomethingNew"}),
            serde_json::json!({"schema_version": 1, "code": {"SomethingNew": {"export": 1}}}),
            serde_json::json!({"schema_version": 2, "code": "NotFound"}),
            serde_json::json!({"unrelated": true}),
        ] {
            let error = ServerFnError::ServerError {
                message: "SomethingNew".into(),
                code: 500,
                details: Some(details),
            };
            let rejection = rejection_of(&error);
            assert_eq!(rejection, Rejection::unknown());
            for locale in [UiLocale::En, UiLocale::Ko] {
                let text = Text::new(locale);
                assert_eq!(
                    text.get(Msg::Refused(rejection)),
                    text.get(Msg::RefusalGeneric)
                );
            }
        }
    }
}
