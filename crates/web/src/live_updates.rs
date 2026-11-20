// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Notifications invalidate views; only reflected server reads supply content.
use core::future::Future;
use dioxus::prelude::*;
use ideapot_wire::{ChangeKind, ChangeNotificationWire, ReflectedReadWire};

#[derive(Clone, Copy)]
pub(crate) struct LiveState {
    pub notification: Signal<Option<ChangeNotificationWire>>,
    #[cfg(feature = "web")]
    pub epoch: Signal<u64>,
    pub applied: Signal<Option<String>>,
}
impl LiveState {
    pub fn minimum(&self, topic: Option<&str>, kinds: &[ChangeKind]) -> Option<String> {
        let notification = self.notification.read();
        let notification = notification.as_ref()?;
        let global = matches!(
            notification.kind,
            ChangeKind::Resync | ChangeKind::AccessRecheck | ChangeKind::Unknown
        );
        let same_topic = topic.is_none_or(|topic| {
            notification
                .topic_id
                .is_some_and(|id| id.to_string() == topic)
        });
        (global || (same_topic && kinds.contains(&notification.kind)))
            .then(|| notification.cursor.clone())
    }
}

/// Retain the latest applicable minimum across unrelated notifications. The
/// memo also prevents those unrelated changes from restarting pending reads.
pub(crate) fn use_minimum(
    topic: Option<String>,
    kinds: &'static [ChangeKind],
) -> Memo<Option<String>> {
    let live = use_context::<LiveState>();
    let mut previous_topic = topic.clone();
    let mut retained = None;
    use_memo(use_reactive!(|topic| {
        if previous_topic != topic {
            retained = None;
            previous_topic = topic.clone();
        }
        if let Some(minimum) = live.minimum(topic.as_deref(), kinds) {
            retained = Some(minimum);
        }
        retained.clone()
    }))
}

#[cfg(feature = "server")]
pub(crate) fn reflected<T>(
    value: T,
    position: ideapot_kernel::LedgerPosition,
    minimum: Option<String>,
) -> Result<ReflectedReadWire<T>, ServerFnError> {
    let codec = crate::app_state::app_state().cursor.as_ref();
    let minimum = minimum
        .as_deref()
        .map(|token| codec.decode(token))
        .transpose()
        .map_err(|_| ServerFnError::new("request failed"))?;
    if minimum.is_some_and(|minimum| position < minimum) {
        return Ok(ReflectedReadWire::Pending);
    }
    let cursor = codec
        .encode(position)
        .map_err(|_| ServerFnError::new("request failed"))?;
    Ok(ReflectedReadWire::Ready { value, cursor })
}

pub(crate) async fn read_reflected<T, F, Fut>(read: F) -> Result<(T, String), ServerFnError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<ReflectedReadWire<T>, ServerFnError>>,
{
    #[cfg(feature = "web")]
    return retry_until_reflected(read, || gloo_timers::future::TimeoutFuture::new(250)).await;
    #[cfg(not(feature = "web"))]
    {
        let mut read = read;
        match read().await? {
            ReflectedReadWire::Ready { value, cursor } => Ok((value, cursor)),
            ReflectedReadWire::Pending => {
                Err(ServerFnError::new(crate::machine_text::REFLECTION_PENDING))
            }
        }
    }
}

/// Repeats a read until it reflects its minimum; a pending result never yields content.
#[cfg(any(feature = "web", test))]
async fn retry_until_reflected<T, F, Fut, P, PFut>(
    mut read: F,
    mut pause: P,
) -> Result<(T, String), ServerFnError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<ReflectedReadWire<T>, ServerFnError>>,
    P: FnMut() -> PFut,
    PFut: Future<Output = ()>,
{
    loop {
        match read().await? {
            ReflectedReadWire::Ready { value, cursor } => return Ok((value, cursor)),
            ReflectedReadWire::Pending => pause().await,
        }
    }
}

/// Unreadable, unknown-version and unknown-kind notifications reset protected
/// state exactly like an access recheck; an unknown version carries no topic.
#[cfg(any(feature = "web", test))]
fn classify_notification(
    parsed: Option<ChangeNotificationWire>,
) -> (Option<ChangeNotificationWire>, bool) {
    let mut parsed = parsed;
    if let Some(notification) = parsed.as_mut() {
        if notification.schema_version != 1 {
            notification.kind = ChangeKind::Unknown;
            notification.topic_id = None;
        }
    }
    let reset = parsed.as_ref().is_none_or(|notification| {
        matches!(
            notification.kind,
            ChangeKind::AccessRecheck | ChangeKind::Unknown
        )
    });
    (parsed, reset)
}

#[component]
pub(crate) fn LiveConnection() -> Element {
    #[cfg(feature = "web")]
    {
        use std::rc::Rc;
        use wasm_bindgen::{closure::Closure, JsCast};
        let mut live = use_context::<LiveState>();
        let connection = use_hook(move || {
            let Ok(source) = web_sys::EventSource::new("/api/events") else {
                return Rc::new(None);
            };
            let handler = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
                move |event: web_sys::MessageEvent| {
                    let (parsed, reset) =
                        classify_notification(event.data().as_string().and_then(|data| {
                            serde_json::from_str::<ChangeNotificationWire>(&data).ok()
                        }));
                    if reset {
                        // Keyed protected route subtree unmounts all cached bodies, forms,
                        // private sessions, selections and previews before another read.
                        live.applied.set(None);
                        live.epoch += 1;
                    }
                    live.notification.set(parsed);
                },
            );
            let error_handler = {
                let mut live = live;
                let source = source.clone();
                Closure::<dyn FnMut(web_sys::Event)>::new(move |_error| {
                    // A closed EventSource no longer reconnects: the session
                    // endpoint refuses authentication, so protected UI must
                    // not keep the last authorized state rendered.
                    if source.ready_state() == web_sys::EventSource::CLOSED {
                        live.applied.set(None);
                        live.epoch += 1;
                    }
                })
            };
            if source
                .add_event_listener_with_callback("change", handler.as_ref().unchecked_ref())
                .is_err()
            {
                source.close();
                return Rc::new(None);
            }
            if source
                .add_event_listener_with_callback("error", error_handler.as_ref().unchecked_ref())
                .is_err()
            {
                source.close();
                return Rc::new(None);
            }
            Rc::new(Some((source, handler, error_handler)))
        });
        use_drop(move || {
            if let Some((source, handler, error_handler)) = connection.as_ref() {
                let _ = source.remove_event_listener_with_callback(
                    "change",
                    handler.as_ref().unchecked_ref(),
                );
                let _ = source.remove_event_listener_with_callback(
                    "error",
                    error_handler.as_ref().unchecked_ref(),
                );
                source.close();
            }
        });
    }
    rsx! {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn notification(schema_version: u16, kind: ChangeKind) -> ChangeNotificationWire {
        ChangeNotificationWire {
            schema_version,
            kind,
            topic_id: Some(ideapot_kernel::Uuid::from_u128(7)),
            cursor: "token".to_owned(),
        }
    }

    #[test]
    fn unreadable_unknown_version_and_unknown_kind_reset_like_an_access_recheck() {
        assert_eq!(classify_notification(None), (None, true));
        let (parsed, reset) = classify_notification(Some(notification(2, ChangeKind::Material)));
        assert!(reset);
        let parsed = parsed.expect("an unknown version is kept as an unknown notification");
        assert_eq!(parsed.kind, ChangeKind::Unknown);
        assert_eq!(parsed.topic_id, None);
        for kind in [ChangeKind::Unknown, ChangeKind::AccessRecheck] {
            assert!(classify_notification(Some(notification(1, kind))).1);
        }
        for kind in [
            ChangeKind::Resync,
            ChangeKind::Topic,
            ChangeKind::Material,
            ChangeKind::Claim,
            ChangeKind::Share,
            ChangeKind::AiSession,
            ChangeKind::ExpertRequest,
            ChangeKind::Understanding,
            ChangeKind::Agreement,
            ChangeKind::Execution,
            ChangeKind::ParticipationScope,
            ChangeKind::ClientRelay,
        ] {
            let input = notification(1, kind);
            assert_eq!(
                classify_notification(Some(input.clone())),
                (Some(input), false)
            );
        }
    }

    #[test]
    fn pending_reads_retry_without_yielding_content_until_reflected() {
        let reads = Cell::new(0_u32);
        let pauses = Cell::new(0_u32);
        let future = retry_until_reflected(
            || {
                reads.set(reads.get() + 1);
                std::future::ready(Ok(if reads.get() < 3 {
                    ReflectedReadWire::Pending
                } else {
                    ReflectedReadWire::Ready {
                        value: "reflected",
                        cursor: "token".to_owned(),
                    }
                }))
            },
            || {
                pauses.set(pauses.get() + 1);
                std::future::ready(())
            },
        );
        let mut future = std::pin::pin!(future);
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        let std::task::Poll::Ready(result) = future.as_mut().poll(&mut context) else {
            panic!("ready reads and pauses complete in one poll");
        };
        assert_eq!(result.unwrap(), ("reflected", "token".to_owned()));
        assert_eq!((reads.get(), pauses.get()), (3, 2));
    }
}
