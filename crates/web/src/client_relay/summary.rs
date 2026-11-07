// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;

/// S-02's content-free read, separate from the workbench and official view.
#[component]
pub fn ClientRelaySummary(topic_id: String) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum =
        crate::live_updates::use_minimum(Some(topic_id.clone()), CLIENT_RELAY_SUMMARY_KINDS);
    let mut reload = use_signal(|| 0_u64);
    let mut snapshot = use_signal(|| None::<(ClientRelaySummaryWire, String)>);
    let resource = use_resource(use_reactive!(|topic_id| {
        let _ = reload();
        let minimum = minimum();
        async move {
            #[cfg(feature = "web")]
            if minimum.is_some() {
                gloo_timers::future::TimeoutFuture::new(300).await;
            }
            let result = crate::live_updates::read_reflected(|| {
                read_client_relay_summary_reflected(topic_id.clone(), minimum.clone())
            })
            .await;
            if let Ok((_, cursor)) = &result {
                if minimum.is_some() {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            result
        }
    }));
    let response = resource.read();
    let denied = matches!(
        &*response,
        Some(Err(ServerFnError::ServerError { message, .. })) if message == "not found"
    );
    if denied && snapshot.peek().is_some() {
        snapshot.set(None);
    }
    if let Some(Ok(value)) = &*response {
        if snapshot.peek().as_ref() != Some(value) {
            snapshot.set(Some(value.clone()));
        }
    }
    let failed = matches!(&*response, Some(Err(_)));
    drop(response);
    rsx! {
        ClientRelaySummaryDisplay {
            topic_id,
            snapshot: snapshot(),
            failed,
            denied,
            onretry: move |_| reload += 1,
        }
    }
}

#[component]
pub(super) fn ClientRelaySummaryDisplay(
    topic_id: String,
    snapshot: Option<(ClientRelaySummaryWire, String)>,
    failed: bool,
    denied: bool,
    onretry: EventHandler<()>,
) -> Element {
    if denied {
        return rsx! {};
    }
    let cursor = snapshot.as_ref().map(|(_, cursor)| cursor.as_str());
    rsx! {
        section {
            id: "client-relay-summary",
            "data-component": "client-relay-summary",
            "aria-label": "Client relay summary",
            "data-reflected-cursor": cursor,
            class: "my-4 border border-border-default p-4 text-doc-body",
            if let Some((data, _)) = snapshot.as_ref() {
                p { id: "client-relay-summary-counts",
                    if data.questions == 0 && data.statements == 0 {
                        "No client questions or client statements are recorded yet."
                    } else {
                        "Client questions: {data.questions} kept · {data.unconfirmed_questions} unconfirmed by client · {data.no_response_questions} with no response recorded (not an answer, agreement or acceptance). Client statements recorded: {data.statements}."
                    }
                }
                if let Some(official) = data.official.as_ref() {
                    {
                        let (status, past, line) = client_review_status(
                            official.official_version,
                            official.latest_client_relay.as_ref(),
                            official.latest_client_review.as_ref(),
                        );
                        rsx! {
                            p {
                                id: "client-relay-summary-review",
                                "data-client-review": status,
                                "data-past-client-review": past,
                                "{line}"
                            }
                        }
                    }
                }
            } else if failed {
                p { id: "client-relay-summary-error", role: "alert",
                    "The client relay summary could not be loaded."
                }
                button {
                    id: "client-relay-summary-retry",
                    r#type: "button",
                    onclick: move |_| onretry.call(()),
                    "Retry client relay summary"
                }
            } else {
                p { id: "client-relay-summary-loading", "Loading client relay summary…" }
            }
            Link {
                to: crate::routes::Route::ClientRelay { topic_id },
                id: "client-relay-link",
                class: "text-ui text-ink-soft underline",
                "Client relay (S-11)"
            }
        }
    }
}
