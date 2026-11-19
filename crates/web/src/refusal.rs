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
